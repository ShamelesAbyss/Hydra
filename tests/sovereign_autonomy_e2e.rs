//! Project SOVEREIGN AUTONOMY (`v2.2.0`) End-to-End Integration Suite:
//! - Dual-network Treasury isolation (Testnet vs Mainnet) & cross-network key reuse refusal.
//! - Auto-proposed financial boundaries (`propose_financial_boundaries`) scaled from wallet equity.
//! - Full autonomous Testnet lifecycle independent of Mainnet profitability certification:
//!   OBSERVATION -> ActivateAutonomousTestnet -> bounded execution & FundingAwareCarry ->
//!   PauseNewEntries -> ResumeEntries -> explainable recent_decisions -> COGNITION auto-disable ->
//!   ControlledCloseAndShutdown.
//! - Cross-scope enforcement: TestnetSandbox grant rejected on ProductionMainnet; Mainnet worker
//!   refuses ActivateAutonomousTestnet; Testnet worker refuses ActivateRestrictedPilot.
//! - TaskRegistry non-essential cancellation preserving essential engine/supervisor & ResourceMonitor throttling.

use async_trait::async_trait;
use chrono::{Duration, Utc};
use hydra::adapters::account_evidence::{AccountExposureEvidence, PositionEvidence};
use hydra::adapters::{OrderReceipt, VenueAdapter, VenuePosition};
use hydra::aegis::AccountSnapshot;
use hydra::autonomy::{ResourceMonitor, TaskKind, TaskRegistry};
use hydra::cognition_shadow::InferredRegime;
use hydra::config::AppConfig;
use hydra::core::{Candle, MarketSnapshot, OrderIntent, OrderResult, Side, VenueKind};
use hydra::engine_ipc::{EngineControlCommand, EngineIpcClient, CONTROLLED_CLOSE_CONFIRMATION};
use hydra::engine_worker::{run_headless_engine_worker_with_venues, EngineWorkerConfig};
use hydra::execution_recovery::{ExchangeOrderSnapshot, InstrumentOrderConstraints};
use hydra::fang_engine::{
    FangMarketInput, FangUnifiedPlanner, StrategyFamily, UnifiedStrategyConfig,
};
use hydra::fang_planner::PlanningBudget;
use hydra::hunter_microstructure::{MicrostructureSampleCounts, MicrostructureSnapshot};
use hydra::hyperliquid_wire::derive_address;
use hydra::ledger::{ExchangeFill, FillSide, FundingPayment, PnlConvention, TokenAmount};
use hydra::live_gate::{
    authorize_autonomous_testnet_session, autonomous_testnet_consent_text,
    require_entry_mutation_authority, restricted_pilot_consent_text, EntryMutationContext,
    PilotAuthorityCell, PilotOrderType, TestnetSessionRequest,
};
use hydra::protective_orders::ProtectiveOrderSpec;
use hydra::settlement::SettlementStore;
use hydra::synapse_bus::DataProvenance;
use hydra::treasury::{propose_financial_boundaries, TradingNetwork, TreasuryStore};
use hydra::trusted_evidence::TrustStore;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const TESTNET_KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const MAINNET_KEY: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";

#[derive(Default)]
struct TestnetVenueState {
    bars: BTreeMap<String, Vec<Candle>>,
    mids: BTreeMap<String, f64>,
    funding_bps_1h: BTreeMap<String, Option<f64>>,
    equity_usd: f64,
    next_oid: u64,
    next_tid: u64,
    positions: Vec<VenuePosition>,
    stops: Vec<ProtectiveOrderSpec>,
    fills: Vec<ExchangeFill>,
    fundings: Vec<FundingPayment>,
    entry_submissions: usize,
    close_submissions: usize,
}

#[derive(Clone)]
struct ControlledTestnetVenue {
    st: Arc<Mutex<TestnetVenueState>>,
    pilot_cell: Arc<Mutex<Option<PilotAuthorityCell>>>,
    account: String,
    signer: String,
}

impl ControlledTestnetVenue {
    fn new(st: Arc<Mutex<TestnetVenueState>>, account: &str, signer: &str) -> Self {
        Self {
            st,
            pilot_cell: Arc::new(Mutex::new(None)),
            account: account.to_string(),
            signer: signer.to_string(),
        }
    }
}

#[async_trait]
impl VenueAdapter for ControlledTestnetVenue {
    fn kind(&self) -> VenueKind {
        VenueKind::Hyperliquid
    }
    fn is_production_venue(&self) -> bool {
        false
    }
    fn attach_pilot_authority(&self, cell: PilotAuthorityCell) {
        *self.pilot_cell.lock().unwrap() = Some(cell);
    }
    fn account_identity(&self) -> Option<(String, String)> {
        Some((self.account.clone(), self.signer.clone()))
    }
    async fn ping(&self) -> anyhow::Result<()> {
        Ok(())
    }
    async fn snapshot(&self, symbol: &str, lookback: usize) -> anyhow::Result<MarketSnapshot> {
        let g = self.st.lock().unwrap();
        let candles = g.bars.get(symbol).cloned().unwrap_or_default();
        let slice = if candles.len() > lookback {
            candles[candles.len() - lookback..].to_vec()
        } else {
            candles
        };
        let mid = *g
            .mids
            .get(symbol)
            .ok_or_else(|| anyhow::anyhow!("missing mid for {symbol}"))?;
        let funding = g.funding_bps_1h.get(symbol).copied().unwrap_or(None);
        Ok(MarketSnapshot {
            venue: "hyperliquid".into(),
            symbol: symbol.into(),
            mid,
            bid: Some(mid * 0.9999),
            ask: Some(mid * 1.0001),
            spread_bps: Some(2.0),
            l2_depth_usd: Some(250_000.0),
            funding_bps_1h: funding,
            last_update: Utc::now(),
            observed_exchange_ts_ms: Some(Utc::now().timestamp_millis()),
            candles: slice,
            microstructure: None,
        })
    }
    async fn open_positions(&self) -> anyhow::Result<Vec<VenuePosition>> {
        Ok(self.st.lock().unwrap().positions.clone())
    }
    async fn submit_order(&self, intent: &OrderIntent) -> anyhow::Result<OrderResult> {
        Ok(self.submit_order_with_evidence(intent).await?.result)
    }
    async fn submit_order_with_evidence(
        &self,
        intent: &OrderIntent,
    ) -> anyhow::Result<OrderReceipt> {
        let mid = {
            let g = self.st.lock().unwrap();
            g.mids.get(&intent.symbol).copied().unwrap_or(100.0)
        };
        let fill_px = intent.limit_price.unwrap_or(mid);
        if !intent.reduce_only {
            let cell = self.pilot_cell.lock().unwrap().clone();
            let notional = Decimal::try_from(fill_px * intent.size)?;
            let fee = (notional * Decimal::new(5, 4)).round_dp(6);
            let ctx = EntryMutationContext {
                production: false,
                account: &self.account,
                signer: &self.signer,
                symbol: &intent.symbol,
                strategy_id: intent.source_signal.as_deref().unwrap_or(""),
                order_type: PilotOrderType::LimitIoc,
                requested_leverage: Decimal::ONE,
                requested_notional_usd: notional + fee,
                current_exposure_usd: Decimal::ZERO,
                emergency_suspended: false,
            };
            require_entry_mutation_authority(cell.as_ref(), &ctx, Utc::now().timestamp_millis())?;
        }
        let mut g = self.st.lock().unwrap();
        g.next_oid += 1;
        g.next_tid += 1;
        let oid = g.next_oid;
        let tid = g.next_tid;
        let qty_dec = Decimal::try_from(intent.size)
            .unwrap_or(Decimal::ZERO)
            .round_dp(4);
        let px_dec = Decimal::try_from(fill_px)
            .unwrap_or(Decimal::ONE)
            .round_dp(2);
        if !intent.reduce_only {
            g.entry_submissions += 1;
            let signed_sz = if intent.side.is_buy() {
                intent.size
            } else {
                -intent.size
            };
            g.positions.push(VenuePosition {
                symbol: intent.symbol.clone(),
                size: signed_sz,
                entry_price: fill_px,
                unrealized_pnl: 0.0,
                leverage: 1.0,
            });
        } else {
            g.close_submissions += 1;
            g.positions
                .retain(|p| !p.symbol.eq_ignore_ascii_case(&intent.symbol));
        }
        g.fills.push(ExchangeFill {
            fill_id: format!("tn-tid-{tid}"),
            order_id: oid,
            client_order_id: Some(intent.id.clone()),
            symbol: intent.symbol.clone(),
            side: if intent.side.is_buy() {
                FillSide::Buy
            } else {
                FillSide::Sell
            },
            quantity: qty_dec,
            price: px_dec,
            closed_pnl_usdc: None,
            pnl_convention: PnlConvention::BeforeFees,
            fee: Some(TokenAmount {
                token: "USDC".into(),
                amount: Decimal::new(5, 2),
            }),
            timestamp_ms: Utc::now().timestamp_millis().max(1),
        });
        Ok(OrderReceipt {
            result: OrderResult {
                intent_id: intent.id.clone(),
                accepted: true,
                venue_order_id: Some(oid.to_string()),
                filled_size: intent.size,
                avg_fill_price: Some(fill_px),
                message: "controlled testnet sandbox fill".into(),
            },
            precise_fill: None,
        })
    }
    async fn close_position(
        &self,
        _symbol: &str,
        _size: f64,
        _side_is_buy_to_close: bool,
    ) -> anyhow::Result<OrderResult> {
        anyhow::bail!("use journaled ExecutionEngine::submit")
    }
    async fn account_equity_usd(&self) -> anyhow::Result<f64> {
        Ok(self.st.lock().unwrap().equity_usd)
    }
    async fn account_exposure_evidence(&self) -> anyhow::Result<AccountExposureEvidence> {
        let g = self.st.lock().unwrap();
        let now_ms = Utc::now().timestamp_millis();
        let mut ex_by_mkt = BTreeMap::new();
        let mut pos_ev = Vec::new();
        for p in &g.positions {
            let mark = g.mids.get(&p.symbol).copied().unwrap_or(p.entry_price);
            let ntl = Decimal::try_from((p.size.abs() * mark).max(0.0)).unwrap_or(Decimal::ZERO);
            *ex_by_mkt.entry(p.symbol.clone()).or_insert(Decimal::ZERO) += ntl;
            pos_ev.push(PositionEvidence {
                symbol: p.symbol.clone(),
                signed_size: Decimal::try_from(p.size).unwrap_or(Decimal::ONE),
                entry_price: Decimal::try_from(p.entry_price).unwrap_or(Decimal::ONE),
                notional: ntl,
                liquidation_px: Decimal::try_from(mark * 0.65).ok().map(|d| d.round_dp(2)),
                leverage: Some(Decimal::ONE),
                margin_used: Some(ntl),
            });
        }
        let eq = Decimal::try_from(g.equity_usd).unwrap_or(Decimal::from(500u32));
        Ok(AccountExposureEvidence {
            account: self.account.clone(),
            venue: "hyperliquid".into(),
            environment: "testnet".into(),
            perp_dex: String::new(),
            account_mode: "disabled".into(),
            acquired_started_ms: now_ms,
            acquired_finished_ms: now_ms,
            exchange_time_ms: now_ms,
            snapshot: AccountSnapshot {
                revision: now_ms,
                observed_at_ms: now_ms,
                equity: eq,
                exposure_by_market: ex_by_mkt,
            },
            positions: pos_ev,
            open_orders: Vec::new(),
            withdrawable_collateral: Some(eq),
            total_margin_used: None,
        })
    }
    async fn risk_snapshot(&self) -> anyhow::Result<AccountSnapshot> {
        Ok(self.account_exposure_evidence().await?.snapshot)
    }
    async fn open_exchange_orders(&self) -> anyhow::Result<Vec<ExchangeOrderSnapshot>> {
        Ok(Vec::new())
    }
    async fn list_protective_stops(&self) -> anyhow::Result<Vec<ProtectiveOrderSpec>> {
        Ok(self.st.lock().unwrap().stops.clone())
    }
    async fn place_protective_stop(
        &self,
        spec: &ProtectiveOrderSpec,
    ) -> anyhow::Result<ProtectiveOrderSpec> {
        anyhow::ensure!(spec.reduce_only, "stop must be reduce_only");
        let mut g = self.st.lock().unwrap();
        g.next_oid += 1;
        let mut ack = spec.clone();
        ack.exchange_oid = Some(g.next_oid);
        g.stops.retain(|s| s.cloid != ack.cloid);
        g.stops.push(ack.clone());
        Ok(ack)
    }
    async fn cancel_protective_stop(
        &self,
        _symbol: &str,
        exchange_oid: Option<u64>,
        cloid: &str,
    ) -> anyhow::Result<()> {
        let mut g = self.st.lock().unwrap();
        g.stops.retain(|s| {
            s.cloid != cloid && exchange_oid.is_none_or(|oid| s.exchange_oid != Some(oid))
        });
        Ok(())
    }
    async fn instrument_constraints(
        &self,
    ) -> anyhow::Result<BTreeMap<String, InstrumentOrderConstraints>> {
        let mut out = BTreeMap::new();
        for sym in ["BTC", "ETH", "SOL"] {
            out.insert(
                sym.into(),
                InstrumentOrderConstraints {
                    symbol: sym.into(),
                    tick_size: Decimal::new(1, 2),
                    lot_size: Decimal::new(1, 4),
                    min_notional_usd: Decimal::from(10u32),
                    max_leverage: Decimal::from(10u32),
                },
            );
        }
        Ok(out)
    }
    async fn fetch_account_fills(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> anyhow::Result<Vec<ExchangeFill>> {
        Ok(self.st.lock().unwrap().fills.clone())
    }
    async fn fetch_account_funding(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> anyhow::Result<Vec<FundingPayment>> {
        Ok(self.st.lock().unwrap().fundings.clone())
    }
    async fn fetch_account_cash_flows(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> anyhow::Result<Vec<hydra::settlement::ExternalCashFlow>> {
        Ok(Vec::new())
    }
}

fn flat_or_trending_candles(start_px: f64, step: f64, count: usize, start_ms: i64) -> Vec<Candle> {
    let base = chrono::DateTime::from_timestamp_millis(start_ms).unwrap_or_else(Utc::now);
    (0..count)
        .map(|i| {
            let p = start_px + step * (i as f64);
            Candle {
                ts: base + Duration::minutes(i as i64),
                open: p - step * 0.2,
                high: p + step.abs() * 0.6 + 0.5,
                low: (p - step.abs() * 0.6 - 0.5).max(1.0),
                close: p,
                volume: 5_000.0,
            }
        })
        .collect()
}

#[cfg(not(windows))]
fn patch_test_profile_dpapi(treas_dir: &std::path::Path) {
    let prof_path = treas_dir.join("treasury-profile.json");
    let mut val: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&prof_path).unwrap()).unwrap();
    val["protection_backend"] = serde_json::json!("windows_dpapi_current_user");
    std::fs::write(&prof_path, serde_json::to_vec_pretty(&val).unwrap()).unwrap();
}

#[test]
fn automated_testnet_proof_refuses_a_wallet_owned_by_the_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let testnet = TreasuryStore::new(tmp.path().join("treasury_testnet"));
    let mainnet = TreasuryStore::new(tmp.path().join("treasury_mainnet"));
    let account = derive_address(TESTNET_KEY).unwrap();
    testnet
        .save_offering_for_network(
            TradingNetwork::Testnet,
            Some(&mainnet),
            &account,
            TESTNET_KEY,
            true,
            true,
        )
        .unwrap();
    let _worker_ownership =
        hydra::ownership::AccountOwnership::acquire(&testnet.root().join("ownership"), &account)
            .unwrap();
    let work = tmp.path().join("proof");
    let trust = hydra::trusted_evidence::TrustStore::at_root(tmp.path().join("trust"));
    let result = hydra::autonomy::run_auto_testnet_qualification(
        &testnet,
        &trust,
        &work,
        19.88,
        &AtomicBool::new(false),
        None,
    );
    let error = result.unwrap_err();
    assert!(error
        .to_string()
        .contains("another Hydra controller owns this wallet"));
    assert!(
        !work.exists(),
        "an ownership refusal must precede scenario setup"
    );
}

#[test]
fn dual_network_isolation_and_boundary_proposals_hold() {
    let tmp = tempfile::tempdir().unwrap();
    let tn_store = TreasuryStore::new(tmp.path().join("treasury_testnet"));
    let mn_store = TreasuryStore::new(tmp.path().join("treasury_mainnet"));
    let tn_addr = derive_address(TESTNET_KEY).unwrap();
    let mn_addr = derive_address(MAINNET_KEY).unwrap();

    tn_store
        .save_offering_for_network(
            TradingNetwork::Testnet,
            Some(&mn_store),
            &tn_addr,
            TESTNET_KEY,
            true,
            true,
        )
        .unwrap();

    // Same key on Mainnet MUST be refused cleanly
    let overlap_err = mn_store
        .save_offering_for_network(
            TradingNetwork::Mainnet,
            Some(&tn_store),
            &tn_addr,
            TESTNET_KEY,
            true,
            true,
        )
        .unwrap_err()
        .to_string();
    assert!(
        overlap_err.contains("strictly isolated"),
        "expected cross-network overlap error, got: {overlap_err}"
    );

    // Distinct key succeeds
    mn_store
        .save_offering_for_network(
            TradingNetwork::Mainnet,
            Some(&tn_store),
            &mn_addr,
            MAINNET_KEY,
            true,
            true,
        )
        .unwrap();
    assert!(
        tn_store
            .load_profile()
            .unwrap()
            .unwrap()
            .dedicated_wallet_address
            != mn_store
                .load_profile()
                .unwrap()
                .unwrap()
                .dedicated_wallet_address
    );

    // Boundary auto-proposal scaling across small and larger accounts, plus < $10 refusal
    let below_min = propose_financial_boundaries(
        TradingNetwork::Testnet,
        &tn_addr,
        Decimal::from(5u32),
        BTreeSet::from(["BTC".into()]),
        "adaptive_ema_anchor",
    )
    .unwrap_err()
    .to_string();
    assert!(below_min.contains("$10"), "{below_min}");

    for eq in [
        Decimal::from(10u32),
        Decimal::from(25u32),
        Decimal::from(5_000u32),
    ] {
        for net in [TradingNetwork::Testnet, TradingNetwork::Mainnet] {
            let lim = propose_financial_boundaries(
                net,
                if net.is_testnet() { &tn_addr } else { &mn_addr },
                eq,
                BTreeSet::from(["BTC".into(), "ETH".into()]),
                "funding_aware_carry",
            )
            .unwrap();
            lim.validate().unwrap();
            if net.is_mainnet() {
                assert!(lim.max_leverage <= Decimal::from(2u32));
                assert!(lim.max_allocated_capital_usd <= Decimal::from(250u32));
            } else {
                assert!(lim.max_leverage <= Decimal::from(3u32));
            }
        }
    }
}

#[test]
fn funding_aware_carry_respects_genuine_funding_and_refuses_missing_or_stale() {
    let as_of_ms = Utc::now().timestamp_millis();
    let bars = flat_or_trending_candles(100.0, 0.0, 24, as_of_ms - 3_000_000);
    let cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::FundingAwareCarry],
        ..Default::default()
    };
    let budget = PlanningBudget {
        approved_symbols: BTreeSet::from(["SOL".into()]),
        excluded_symbols: BTreeSet::new(),
        total_remaining_notional: Decimal::from(1_000u32),
        per_symbol_remaining_notional: BTreeMap::from([("SOL".into(), Decimal::from(500u32))]),
        occupied_symbols: BTreeMap::new(),
        confidence_floor: 0.35,
    };

    // 1. Missing funding -> ZERO proposals
    let no_fund_input = FangMarketInput {
        as_of_ms,
        correlation_id: "carry-none".into(),
        watchlist: vec!["SOL".into()],
        candles: BTreeMap::from([("SOL".into(), bars.clone())]),
        marks: BTreeMap::from([("SOL".into(), Decimal::from(100u32))]),
        regimes: BTreeMap::from([("SOL".into(), InferredRegime::MeanRevertingRange)]),
        microstructure: BTreeMap::new(),
        portfolio_equity_usd: Decimal::from(2_000u32),
    };
    let out_none =
        FangUnifiedPlanner::evaluate_and_plan(&no_fund_input, &budget, &cfg, None).unwrap();
    assert!(out_none.report.selected.is_empty());

    // 2. Elevated positive funding (+4.5 bps/h -> 36 bps 8h > cost) -> Short carry proposal
    let ms = MicrostructureSnapshot {
        symbol: "SOL".into(),
        as_of_ms,
        provenance: DataProvenance::DerivedMarketStat,
        order_book_imbalance: Some(0.0),
        top_level_imbalance: Some(0.0),
        trade_flow_imbalance: Some(0.0),
        buyer_volume_usd: 100.0,
        seller_volume_usd: 100.0,
        liquidity_migration_bps: Some(0.0),
        liquidity_deterioration_ratio: Some(1.0),
        spread_current_bps: Some(1.5),
        spread_baseline_bps: Some(1.5),
        spread_widening_ratio: Some(1.0),
        depth_impact_buy_bps: Some(1.0),
        depth_impact_sell_bps: Some(1.0),
        realized_volatility_ann_pct: Some(25.0),
        funding_bps_1h: Some(4.5),
        open_interest_delta_pct: Some(0.0),
        adverse_selection_score: Some(0.1),
        sample_counts: MicrostructureSampleCounts {
            bid_levels: 5,
            ask_levels: 5,
            causal_trades: 10,
            depth_history: 5,
            completed_candles: 24,
            oi_samples: 5,
        },
        limitations: Vec::new(),
    };
    let fund_input = FangMarketInput {
        as_of_ms,
        correlation_id: "carry-pos".into(),
        watchlist: vec!["SOL".into()],
        candles: BTreeMap::from([("SOL".into(), bars)]),
        marks: BTreeMap::from([("SOL".into(), Decimal::from(100u32))]),
        regimes: BTreeMap::from([("SOL".into(), InferredRegime::MeanRevertingRange)]),
        microstructure: BTreeMap::from([("SOL".into(), ms)]),
        portfolio_equity_usd: Decimal::from(2_000u32),
    };
    let out_pos = FangUnifiedPlanner::evaluate_and_plan(&fund_input, &budget, &cfg, None).unwrap();
    assert_eq!(out_pos.report.selected.len(), 1);
    assert_eq!(
        out_pos.report.selected[0].signal.strategy,
        "funding_aware_carry"
    );
    assert_eq!(out_pos.report.selected[0].signal.side, Side::Short);
}

#[tokio::test]
async fn autonomous_testnet_lifecycle_pause_resume_decisions_cognition_and_cross_scope_refusal() {
    let tmp = tempfile::tempdir().unwrap();
    let tn_treas_dir = tmp.path().join("treasury_testnet");
    let tn_treas = TreasuryStore::new(tn_treas_dir.clone());
    let account = derive_address(TESTNET_KEY).unwrap();
    tn_treas
        .save_offering_for_network(
            TradingNetwork::Testnet,
            None,
            &account,
            TESTNET_KEY,
            true,
            true,
        )
        .unwrap();
    #[cfg(not(windows))]
    patch_test_profile_dpapi(&tn_treas_dir);

    let limits = propose_financial_boundaries(
        TradingNetwork::Testnet,
        &account,
        Decimal::from(500u32),
        BTreeSet::from(["BTC".into(), "ETH".into()]),
        "adaptive_ema_anchor",
    )
    .unwrap();
    let tn_consent = autonomous_testnet_consent_text(&limits);
    let mn_consent = restricted_pilot_consent_text(&limits);

    let u_cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::AdaptiveEmaAnchor],
        ..Default::default()
    };
    let cfg_path = tmp.path().join("testnet_cfg.json");
    std::fs::write(&cfg_path, serde_json::to_vec_pretty(&u_cfg).unwrap()).unwrap();
    let strat_sha = u_cfg.config_sha3().unwrap();

    // 1. Cross-scope check: TestnetSandbox grant MUST be refused on ProductionMainnet!
    let tn_grant = authorize_autonomous_testnet_session(TestnetSessionRequest {
        strategy_config_sha3: &strat_sha,
        risk_policy_sha3: "risk-sha",
        limits: limits.clone(),
        owner_consent_statement: &tn_consent,
        adapter_account: &account,
        engine_signer: &account,
        treasury_profile: tn_treas.load_profile().unwrap().as_ref(),
        treasury_key_present: true,
        emergency_suspended: false,
        now_ms: Utc::now().timestamp_millis(),
    })
    .unwrap();
    let cell = PilotAuthorityCell::new();
    cell.set_deployed_digests(&strat_sha, "risk-sha");
    cell.attach(tn_grant);
    let cross_err = require_entry_mutation_authority(
        Some(&cell),
        &EntryMutationContext {
            production: true,
            account: &account,
            signer: &account,
            symbol: "BTC",
            strategy_id: "adaptive_ema_anchor",
            order_type: PilotOrderType::LimitIoc,
            requested_leverage: Decimal::ONE,
            requested_notional_usd: Decimal::from(50u32),
            current_exposure_usd: Decimal::ZERO,
            emergency_suspended: false,
        },
        Utc::now().timestamp_millis(),
    )
    .unwrap_err()
    .to_string();
    assert!(
        cross_err.contains("does not match required transport scope"),
        "{cross_err}"
    );

    // 2. Empty Mainnet TrustStore MUST NOT block Testnet worker!
    let empty_trust_dir = tmp.path().join("empty_trust");
    let _empty_trust = TrustStore::at_root(empty_trust_dir.clone());
    let work_root = tmp.path().join("tn_work");
    let db_path = work_root.join("hydra_testnet.db");
    let mut cfg = AppConfig::from_embedded_defaults(&work_root).unwrap();
    cfg.live_trading = true;
    cfg.hl_account_address = Some(account.clone());

    let now_ms = Utc::now().timestamp_millis();
    let v_state = Arc::new(Mutex::new(TestnetVenueState {
        bars: BTreeMap::from([(
            "BTC".into(),
            flat_or_trending_candles(60_000.0, 220.0, 20, now_ms - 2_000_000),
        )]),
        mids: BTreeMap::from([("BTC".into(), 64_180.0)]),
        equity_usd: 500.0,
        next_oid: 100,
        next_tid: 200,
        ..Default::default()
    }));
    let venue = ControlledTestnetVenue::new(v_state.clone(), &account, &account);
    let stop = Arc::new(AtomicBool::new(false));
    let w_cfg = EngineWorkerConfig {
        network: TradingNetwork::Testnet,
        root: work_root.clone(),
        db_path: db_path.clone(),
        engine_id: "tn-e2e".into(),
        symbols: vec!["BTC".into()],
        poll_interval_ms: 200,
        max_ticks: None,
        strategy_config: Some(cfg_path),
        offline_fixture: false,
        pilot_capable: true,
        supervisor_pid: Some(std::process::id()),
        supervisor_heartbeat_timeout_ms: 15_000,
        trust_store_root: Some(empty_trust_dir),
        treasury_root: Some(tn_treas_dir),
    };
    let s2 = stop.clone();
    let mut handle = tokio::spawn(async move {
        run_headless_engine_worker_with_venues(w_cfg, cfg, vec![Box::new(venue)], s2).await
    });

    // Wait for IPC descriptor
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);
    let boot = loop {
        if hydra::engine_ipc::descriptor_path(&work_root, "tn-e2e").is_file() {
            if let Ok(r) = EngineIpcClient::send_command(
                &work_root,
                "tn-e2e",
                EngineIpcClient::next_nonce(),
                EngineControlCommand::GetState,
            ) {
                break r;
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "IPC boot timeout");
        assert!(!handle.is_finished(), "worker exited early");
        tokio::time::sleep(std::time::Duration::from_millis(60)).await;
    };
    assert_eq!(boot.network, "testnet");
    assert_eq!(boot.mode, "OBSERVATION");

    // Testnet worker refuses ActivateRestrictedPilot!
    let wrong_act = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ActivateRestrictedPilot {
            limits: limits.clone(),
            owner_consent_statement: mn_consent,
            expected_strategy_config_sha3: boot.deployed_strategy_config_sha3.clone(),
            expected_risk_policy_sha3: boot.deployed_risk_policy_sha3.clone(),
        },
    )
    .unwrap();
    assert!(!wrong_act.ok);

    // ActivateAutonomousTestnet succeeds even without Mainnet OOS profitability proof!
    let _ = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::SupervisorHeartbeat {
            supervisor_pid: std::process::id(),
        },
    )
    .unwrap();
    let act = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ActivateAutonomousTestnet {
            limits,
            owner_consent_statement: tn_consent,
            expected_strategy_config_sha3: boot.deployed_strategy_config_sha3,
            expected_risk_policy_sha3: boot.deployed_risk_policy_sha3,
        },
    )
    .unwrap();
    assert!(act.ok, "expected Testnet activation: {}", act.message);
    assert_eq!(act.mode, "AUTONOMOUS_TESTNET");
    assert!(act.pilot_active);

    // Wait for entry + stop + decisions feed
    let exec_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        let done = {
            let g = v_state.lock().unwrap();
            g.entry_submissions >= 1 && !g.stops.is_empty()
        };
        if done {
            break;
        }
        assert!(
            tokio::time::Instant::now() < exec_deadline,
            "timed out waiting for Testnet entry"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }

    // Verify PauseNewEntries & ResumeEntries
    let paused = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::PauseNewEntries {
            reason: "Owner inspection".into(),
        },
    )
    .unwrap();
    assert!(paused.ok && paused.entries_paused);
    let st_paused = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::GetState,
    )
    .unwrap();
    assert!(st_paused.entries_paused);
    assert!(!st_paused.recent_decisions.is_empty());

    let resumed = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ResumeEntries {
            reason: "Owner resume".into(),
        },
    )
    .unwrap();
    assert!(resumed.ok && !resumed.entries_paused);

    // Controlled Close & Shutdown cleans up cleanly
    let close_ack = EngineIpcClient::send_command(
        &work_root,
        "tn-e2e",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ControlledCloseAndShutdown {
            confirmation: CONTROLLED_CLOSE_CONFIRMATION.into(),
        },
    )
    .unwrap();
    assert!(close_ack.ok);
    let _ = tokio::time::timeout(std::time::Duration::from_secs(6), &mut handle).await;
    stop.store(true, Ordering::SeqCst);
    assert!(v_state.lock().unwrap().close_submissions >= 1);
    assert!(v_state.lock().unwrap().positions.is_empty());
}

#[test]
fn task_registry_and_resource_monitor_enforce_owner_priorities() {
    let reg = TaskRegistry::new();
    let sup = reg.register("sup", TaskKind::EngineSupervisor, "watchdog");
    let wrk = reg.register("wrk", TaskKind::EngineWorker, "worker");
    let res = reg.register("res", TaskKind::AutonomousResearch, "nsga2");
    assert_eq!(reg.stop_nonessential_tasks(), 1);
    assert!(res.is_cancelled());
    assert!(!sup.is_cancelled());
    assert!(!wrk.is_cancelled());

    let tmp = tempfile::tempdir().unwrap();
    let db = tmp.path().join("res.db");
    let mut mon = ResourceMonitor::new(60);
    let snap = mon.sample(tmp.path(), &db, 16.0, 20);
    assert!(snap.logical_cores >= 1);
    let th = ResourceMonitor::compute_throttle(60, 50.0, 800, Some(512), Some(94.0));
    assert!(th.active);
    assert!(th.pause_background_research);
    assert!(th.recommended_frame_cap <= 30);
}

#[tokio::test]
async fn cognition_auto_disables_deteriorating_strategy_after_verified_losses() {
    let tmp = tempfile::tempdir().unwrap();
    let work_root = tmp.path().join("cog_work");
    let db_path = work_root.join("hydra_cognition.db");
    let account = derive_address(TESTNET_KEY).unwrap();

    std::fs::create_dir_all(&work_root).unwrap();
    let storage = hydra::storage::Storage::open(&db_path).unwrap();
    storage.migrate().unwrap();
    storage
        .set_meta_kv("settlement_risk_sym:BTC", "20")
        .unwrap();
    let store = SettlementStore::open(storage.clone(), account.to_lowercase()).unwrap();

    let t0 = Utc::now().timestamp_millis() - 600_000;
    for i in 0..6i64 {
        let open_ts = t0 + i * 60_000;
        let close_ts = open_ts + 30_000;
        let oid_base = (i as u64 + 1) * 10;
        let buy = ExchangeFill {
            fill_id: format!("cog-buy-{i}"),
            order_id: oid_base,
            client_order_id: Some(format!("cog-cid-b-{i}")),
            symbol: "BTC".into(),
            side: FillSide::Buy,
            quantity: Decimal::new(1, 2),
            price: Decimal::from(60_000u32),
            closed_pnl_usdc: None,
            pnl_convention: PnlConvention::BeforeFees,
            fee: Some(TokenAmount {
                token: "USDC".into(),
                amount: Decimal::new(5, 2),
            }),
            timestamp_ms: open_ts,
        };
        let sell = ExchangeFill {
            fill_id: format!("cog-sell-{i}"),
            order_id: oid_base + 1,
            client_order_id: Some(format!("cog-cid-s-{i}")),
            symbol: "BTC".into(),
            side: FillSide::Sell,
            quantity: Decimal::new(1, 2),
            price: Decimal::from(58_000u32),
            closed_pnl_usdc: None,
            pnl_convention: PnlConvention::BeforeFees,
            fee: Some(TokenAmount {
                token: "USDC".into(),
                amount: Decimal::new(5, 2),
            }),
            timestamp_ms: close_ts,
        };
        store
            .record_fill(&buy, Some("adaptive_ema_anchor"))
            .unwrap();
        store
            .record_fill(&sell, Some("adaptive_ema_anchor"))
            .unwrap();
    }
    store
        .record_funding_coverage(&hydra::settlement::FundingCoverageWindow {
            symbol: "BTC".into(),
            start_ms: t0 - 1_000,
            end_ms: Utc::now().timestamp_millis() + 60_000,
            complete: true,
        })
        .unwrap();
    let (_rts, emitted) = store.recompute_and_commit().unwrap();
    assert_eq!(emitted.len(), 6, "all six round trips must settle");

    // Include one settled trade with only symbol-level risk. The other
    // trades have risk explicitly bound to their historical round trips.
    for outcome in emitted.iter().take(5) {
        storage
            .set_meta_kv(
                &format!("settlement_risk_rt:{}", outcome.round_trip_id),
                "20",
            )
            .unwrap();
    }

    let mut cfg = AppConfig::from_embedded_defaults(&work_root).unwrap();
    cfg.live_trading = false;
    cfg.hl_account_address = Some(account.clone());

    let now_ms = Utc::now().timestamp_millis();
    let v_state = Arc::new(Mutex::new(TestnetVenueState {
        bars: BTreeMap::from([(
            "BTC".into(),
            flat_or_trending_candles(60_000.0, 220.0, 20, now_ms - 2_000_000),
        )]),
        mids: BTreeMap::from([("BTC".into(), 64_180.0)]),
        equity_usd: 500.0,
        next_oid: 100,
        next_tid: 200,
        ..Default::default()
    }));
    let venue = ControlledTestnetVenue::new(v_state, &account, &account);
    let authority = hydra::engine_ipc::EngineControlAuthority::new(
        "cog-test",
        Arc::new(AtomicBool::new(false)),
        Some(storage.clone()),
    );
    let mut engine = hydra::core::engine::Engine::new_with_venues_scoped(
        cfg,
        storage,
        vec![Box::new(venue)],
        vec!["BTC".into()],
        false,
        None,
        Some(authority.clone()),
        None,
        None,
        Some(store),
        BTreeMap::new(),
        false,
        None,
    )
    .await
    .unwrap();
    assert_eq!(
        engine.learning_samples().len(),
        5,
        "only round trips with an explicit risk binding should enter learning"
    );

    let _ = engine.step_once(1).await.unwrap();
    let st = authority.snapshot();
    assert!(
        st.recent_decisions
            .iter()
            .any(|d| d.strategy == "adaptive_ema_anchor" && d.outcome == "strategy_disabled"),
        "expected COGNITION auto-disable decision explanation, got: {:?}",
        st.recent_decisions
    );
}
