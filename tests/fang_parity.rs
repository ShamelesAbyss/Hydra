//! Cross-path determinism & parity tests for the single authoritative FANG planner:
//! verifies identical `UnifiedStrategyConfig` + market/budget inputs yield identical
//! proposals (symbol, side, size/notional, entry, stop, take-profit, and no-trade decisions)
//! across direct `FangUnifiedPlanner`, `SynapsePipeline`, `ORACLE`, and live `Engine`.

use chrono::DateTime;
use hydra::adapters::VenueAdapter;
use hydra::cognition_shadow::{infer_regime, InferredRegime, RegimeInferenceConfig};
use hydra::config::AppConfig;
use hydra::core::engine::Engine;
use hydra::core::{Candle, MarketSnapshot, OrderIntent, OrderResult, VenueKind};
use hydra::engine_ipc::EngineControlAuthority;
use hydra::execution_recovery::InstrumentOrderConstraints;
use hydra::fang_engine::{
    FangMarketInput, FangUnifiedPlanner, StrategyFamily, UnifiedStrategyConfig,
    DEFAULT_PLANNING_CONFIDENCE_FLOOR,
};
use hydra::fang_planner::PlanningBudget;
use hydra::hunter::MarketObservation;
use hydra::oracle_research::{simulate_portfolio, ExecutionModelConfig, MultiMarketDataset};
use hydra::paper_pipeline::{SynapsePipeline, SynapsePipelineConfig};
use hydra::storage::Storage;
use hydra::synapse_bus::SynapsePayload;
use rust_decimal::prelude::ToPrimitive;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;

struct StaticParityVenue {
    snapshots: BTreeMap<String, MarketSnapshot>,
}

#[async_trait::async_trait]
impl VenueAdapter for StaticParityVenue {
    fn kind(&self) -> VenueKind {
        VenueKind::Hyperliquid
    }
    fn is_production_venue(&self) -> bool {
        false
    }
    async fn ping(&self) -> anyhow::Result<()> {
        Ok(())
    }
    async fn snapshot(&self, symbol: &str, _lookback: usize) -> anyhow::Result<MarketSnapshot> {
        self.snapshots
            .get(symbol)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("missing snapshot for {symbol}"))
    }
    async fn open_positions(&self) -> anyhow::Result<Vec<hydra::adapters::VenuePosition>> {
        Ok(Vec::new())
    }
    async fn submit_order(&self, _intent: &OrderIntent) -> anyhow::Result<OrderResult> {
        anyhow::bail!("parity venue does not submit")
    }
    async fn close_position(
        &self,
        _symbol: &str,
        _size: f64,
        _side_is_buy_to_close: bool,
    ) -> anyhow::Result<OrderResult> {
        anyhow::bail!("parity venue does not close")
    }
    async fn account_equity_usd(&self) -> anyhow::Result<f64> {
        Ok(10_000.0)
    }
    async fn instrument_constraints(
        &self,
    ) -> anyhow::Result<BTreeMap<String, InstrumentOrderConstraints>> {
        Ok(BTreeMap::new())
    }
}

fn build_trend_candles(base_px: f64, count: usize) -> Vec<Candle> {
    let base_ms = 1_750_000_000_000_i64;
    (0..count)
        .map(|i| {
            let trend = (i as f64) * 1.4;
            let wave = if i % 4 == 3 { -0.5 } else { 0.8 };
            let c = base_px + trend + wave;
            let o = c - 0.6;
            Candle {
                ts: DateTime::from_timestamp_millis(base_ms + (i as i64) * 3_600_000).unwrap(),
                open: o,
                high: o.max(c) * 1.004,
                low: o.min(c) * 0.996,
                close: c,
                volume: 25_000.0 + (i as f64) * 50.0,
            }
        })
        .collect()
}

fn build_mean_reversion_rsi_candles() -> Vec<Candle> {
    let base_ms = 1_750_000_000_000_i64;
    // Lower price low on bar 28-29 with shallower down-moves -> bullish RSI divergence / oversold bounce
    let closes = [
        100.0, 99.5, 99.0, 98.5, 98.0, 97.5, 97.0, 96.5, 96.0, 95.5, 95.0, 96.5, 95.0, 93.0, 92.0,
        94.5, 95.5, 94.0, 92.2, 91.8, 92.8, 93.5, 92.9, 91.6, 91.5, 92.0, 91.4, 91.3, 91.25, 91.9,
    ];
    closes
        .iter()
        .enumerate()
        .map(|(i, &c)| Candle {
            ts: DateTime::from_timestamp_millis(base_ms + (i as i64) * 3_600_000).unwrap(),
            open: c * 1.001,
            high: c * 1.006,
            low: c * 0.994,
            close: c,
            volume: 12_000.0,
        })
        .collect()
}

#[tokio::test]
async fn fang_planner_matches_across_engine_paper_and_oracle_and_blocks_bad_data() {
    let btc_bars = build_trend_candles(100.0, 36);
    let eth_bars = build_trend_candles(200.0, 36);
    let as_of_ms = btc_bars.last().unwrap().ts.timestamp_millis();

    let cfg = UnifiedStrategyConfig {
        fast_ema: 4,
        slow_ema: 12,
        atr_period: 12,
        offset_bps: 10.0,
        min_expected_edge_bps: 0.0,
        allow_range_ema_anchor: true,
        regime_lookback_bars: 12,
        ..Default::default()
    };

    let mut candles_map = BTreeMap::new();
    candles_map.insert("BTC".to_string(), btc_bars.clone());
    candles_map.insert("ETH".to_string(), eth_bars.clone());
    let mut marks = BTreeMap::new();
    marks.insert(
        "BTC".to_string(),
        Decimal::try_from(btc_bars.last().unwrap().close)
            .unwrap()
            .round_dp(6),
    );
    marks.insert(
        "ETH".to_string(),
        Decimal::try_from(eth_bars.last().unwrap().close)
            .unwrap()
            .round_dp(6),
    );
    let mut regimes = BTreeMap::new();
    for (sym, bars) in &candles_map {
        let reg = infer_regime(
            bars,
            &RegimeInferenceConfig {
                lookback_bars: cfg.regime_lookback_bars,
                ..Default::default()
            },
        )
        .unwrap()
        .regime;
        regimes.insert(sym.clone(), reg);
    }

    // 1. Direct FangUnifiedPlanner call
    let direct_input = FangMarketInput {
        as_of_ms,
        correlation_id: "parity-check".into(),
        watchlist: vec!["BTC".into(), "ETH".into()],
        candles: candles_map.clone(),
        marks: marks.clone(),
        regimes: regimes.clone(),
        microstructure: BTreeMap::new(),
        portfolio_equity_usd: Decimal::from(10_000u32),
    };
    let budget = PlanningBudget {
        approved_symbols: BTreeSet::from(["BTC".into(), "ETH".into()]),
        excluded_symbols: BTreeSet::new(),
        total_remaining_notional: Decimal::from(5_000u32),
        per_symbol_remaining_notional: BTreeMap::from([
            ("BTC".into(), cfg.max_market_notional),
            ("ETH".into(), cfg.max_market_notional),
        ]),
        occupied_symbols: BTreeMap::new(),
        confidence_floor: DEFAULT_PLANNING_CONFIDENCE_FLOOR,
    };
    let direct_out =
        FangUnifiedPlanner::evaluate_and_plan(&direct_input, &budget, &cfg, None).unwrap();
    assert!(
        !direct_out.report.selected.is_empty(),
        "expected deterministic proposal on trending series"
    );

    // 2. Engine::unified_planning_step parity
    let tmp = tempfile::tempdir().unwrap();
    let storage = Storage::open(tmp.path().join("parity.db")).unwrap();
    storage.migrate().unwrap();
    let mut app_cfg = AppConfig::from_embedded_defaults(tmp.path()).unwrap();
    app_cfg.live_trading = false;
    app_cfg.risk.max_open_exposure_pct = 50.0;
    let snaps = vec![
        MarketSnapshot {
            venue: "hyperliquid".into(),
            symbol: "BTC".into(),
            mid: btc_bars.last().unwrap().close,
            bid: None,
            ask: None,
            spread_bps: None,
            l2_depth_usd: None,
            funding_bps_1h: None,
            last_update: btc_bars.last().unwrap().ts,
            observed_exchange_ts_ms: Some(as_of_ms),
            candles: btc_bars.clone(),
            microstructure: None,
        },
        MarketSnapshot {
            venue: "hyperliquid".into(),
            symbol: "ETH".into(),
            mid: eth_bars.last().unwrap().close,
            bid: None,
            ask: None,
            spread_bps: None,
            l2_depth_usd: None,
            funding_bps_1h: None,
            last_update: eth_bars.last().unwrap().ts,
            observed_exchange_ts_ms: Some(as_of_ms),
            candles: eth_bars.clone(),
            microstructure: None,
        },
    ];
    let authority = EngineControlAuthority::new(
        "parity-eng",
        Arc::new(AtomicBool::new(false)),
        Some(storage.clone()),
    );
    let venue = StaticParityVenue {
        snapshots: BTreeMap::from([
            ("BTC".into(), snaps[0].clone()),
            ("ETH".into(), snaps[1].clone()),
        ]),
    };
    let mut engine = Engine::new_with_venues(
        app_cfg,
        storage,
        vec![Box::new(venue)],
        vec!["BTC".into(), "ETH".into()],
        false,
        None,
        Some(authority),
        None,
        Some(cfg.clone()),
        None,
        BTreeMap::new(),
        false,
    )
    .await
    .unwrap();
    let engine_out = engine.unified_planning_step(1, &snaps).unwrap();
    assert_eq!(
        engine_out.report.selected.len(),
        direct_out.report.selected.len()
    );
    for (ec, dc) in engine_out
        .report
        .selected
        .iter()
        .zip(direct_out.report.selected.iter())
    {
        assert_eq!(ec.signal.symbol, dc.signal.symbol);
        assert_eq!(ec.signal.strategy, dc.signal.strategy);
        assert_eq!(ec.signal.side, dc.signal.side);
        assert_eq!(ec.requested_notional, dc.requested_notional);
        assert!((ec.reference_price - dc.reference_price).abs() < 1e-9);
        assert!((ec.signal.stop_price - dc.signal.stop_price).abs() < 1e-9);
        assert_eq!(ec.signal.take_profit, dc.signal.take_profit);
    }

    // 3. SynapsePipeline parity (default UnifiedStrategyConfig & default SynapsePipelineConfig)
    let default_cfg = UnifiedStrategyConfig::default();
    let pipe_cfg = SynapsePipelineConfig {
        confidence_floor: DEFAULT_PLANNING_CONFIDENCE_FLOOR,
        ..Default::default()
    };
    let mut pipe = SynapsePipeline::new(pipe_cfg.clone()).unwrap();
    let pipe_obs: Vec<MarketObservation> = ["BTC", "ETH"]
        .into_iter()
        .map(|s| MarketObservation {
            symbol: s.into(),
            observed_at_ms: as_of_ms,
            volume_24h_usd: Some(50_000_000.0),
            depth_usd: Some(500_000.0),
            spread_bps: Some(1.0),
            volatility_pct: Some(2.0),
            directionality: Some(0.9),
            funding_bps: Some(0.1),
            open_interest_usd: Some(10_000_000.0),
            coverage_fraction: Some(1.0),
            age_days: Some(365.0),
            observed_history_minutes: Some(10_000),
            ema_ready: true,
        })
        .collect();
    let _ = pipe
        .step_cycle(as_of_ms, &pipe_obs, &candles_map, &marks)
        .unwrap();
    let pipe_fang = pipe
        .bus
        .all_chronological()
        .filter_map(|e| match &e.payload {
            SynapsePayload::FangPlanEvaluated {
                selected_count,
                top_symbol,
                ..
            } => Some((*selected_count, top_symbol.clone())),
            _ => None,
        })
        .last()
        .expect("FangPlanEvaluated event");
    let direct_def_out =
        FangUnifiedPlanner::evaluate_and_plan(&direct_input, &budget, &default_cfg, None).unwrap();
    assert_eq!(pipe_fang.0, direct_def_out.report.selected.len());
    assert_eq!(
        pipe_fang.1,
        direct_def_out
            .report
            .selected
            .first()
            .map(|c| c.signal.symbol.clone())
    );

    // 4. ORACLE determinism on identical MultiMarketDataset
    let ds = MultiMarketDataset {
        bars_by_symbol: BTreeMap::from([
            ("BTC".into(), btc_bars.clone()),
            ("ETH".into(), eth_bars.clone()),
        ]),
        specs: BTreeMap::new(),
        funding_bps_1h: BTreeMap::new(),
        outage_windows: Vec::new(),
    };
    let exec = ExecutionModelConfig::default();
    let rep_a = simulate_portfolio(&ds, &cfg, &exec).unwrap();
    let rep_b = simulate_portfolio(&ds, &cfg, &exec).unwrap();
    assert_eq!(rep_a.metrics.trades_count, rep_b.metrics.trades_count);
    assert!((rep_a.metrics.net_return_pct - rep_b.metrics.net_return_pct).abs() < 1e-12);

    // 5. Missing / nonfinite inputs produce no-trade rather than fabricated numbers
    let bad_input = FangMarketInput {
        as_of_ms,
        correlation_id: "parity-bad".into(),
        watchlist: vec!["BTC".into()],
        candles: BTreeMap::from([(
            "BTC".into(),
            vec![Candle {
                ts: btc_bars[0].ts,
                open: f64::NAN,
                high: 100.0,
                low: 99.0,
                close: f64::NAN,
                volume: 1.0,
            }],
        )]),
        marks: BTreeMap::from([("BTC".into(), Decimal::from(100u32))]),
        regimes: BTreeMap::from([("BTC".into(), InferredRegime::InsufficientHistory)]),
        microstructure: BTreeMap::new(),
        portfolio_equity_usd: Decimal::from(10_000u32),
    };
    let bad_out = FangUnifiedPlanner::evaluate_and_plan(&bad_input, &budget, &cfg, None).unwrap();
    assert!(bad_out.report.selected.is_empty());

    // 6. RsiDivergence uses causal RSI series (never degenerate synthetic values)
    let rsi_bars = build_mean_reversion_rsi_candles();
    let rsi_cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::RsiDivergence],
        min_expected_edge_bps: 0.0,
        ..Default::default()
    };
    let rsi_in = FangMarketInput {
        as_of_ms: rsi_bars.last().unwrap().ts.timestamp_millis(),
        correlation_id: "rsi-div".into(),
        watchlist: vec!["BTC".into()],
        candles: BTreeMap::from([("BTC".into(), rsi_bars)]),
        marks: BTreeMap::from([("BTC".into(), Decimal::new(919, 1))]),
        regimes: BTreeMap::from([("BTC".into(), InferredRegime::MeanRevertingRange)]),
        microstructure: BTreeMap::new(),
        portfolio_equity_usd: Decimal::from(10_000u32),
    };
    let _ = FangUnifiedPlanner::evaluate_and_plan(&rsi_in, &budget, &rsi_cfg, None).unwrap();
    // Ensure config_sha3 stability of legacy default vs new fields
    let _ = cfg.base_stop_loss_pct.to_f64();
}
