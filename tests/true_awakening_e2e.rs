//! Project TRUE AWAKENING (`v2.1.0`) End-to-End Integration, Fault-Drill & Subprocess Suite:
//! - Complete owner activation chain: TrustStore -> TreasuryStore -> supervised pilot-capable worker
//!   -> ActivateRestrictedPilot -> controlled production-shaped execution -> native reduce_only stop
//!   -> SettlementStore -> attributable COGNITION -> position/concurrent caps -> RenewPilotSupervision
//!   -> RevokePilot -> EmergencySuspend -> confirmed ControlledCloseAndShutdown.
//! - Watchdog mutual liveness: dead supervisor PID & stale supervisor heartbeat independently revoke pilot.
//! - Fault/recovery matrix: funding gap -> durable PendingFundingObligation, unresolved intent across
//!   restart never auto-resuming live, external cash-flow HWM adjustment, duplicate fill dedup.
//! - Real compiled-binary subprocess drill (`hydra watchdog-supervise --target engine`) crash/restart
//!   & restart budget exhaustion.

use async_trait::async_trait;
use chrono::{DateTime, Duration, Utc};
use hydra::adapters::account_evidence::{AccountExposureEvidence, PositionEvidence};
use hydra::adapters::{OrderReceipt, VenueAdapter, VenuePosition};
use hydra::aegis::AccountSnapshot;
use hydra::aegis_sovereign::SovereignRiskPolicy;
use hydra::config::AppConfig;
use hydra::core::engine::Engine;
use hydra::core::{
    Candle, MarketSnapshot, OpenPosition, OrderIntent, OrderResult, Side, VenueKind,
};
use hydra::engine_ipc::{EngineControlCommand, EngineIpcClient, CONTROLLED_CLOSE_CONFIRMATION};
use hydra::engine_worker::{run_headless_engine_worker_with_venues, EngineWorkerConfig};
use hydra::execution_recovery::{ExchangeOrderSnapshot, InstrumentOrderConstraints};
use hydra::fang_engine::{StrategyFamily, UnifiedStrategyConfig};
use hydra::ledger::{ExchangeFill, FillSide, FundingPayment, PnlConvention, TokenAmount};
use hydra::live_gate::{
    require_entry_mutation_authority, restricted_pilot_consent_text, EntryMutationContext,
    MonitoredPilotLimits, PilotAuthorityCell, PilotOrderType,
};
use hydra::oracle_research::{InstrumentSpec, MultiMarketDataset};
use hydra::order_status::{Observation, Outcome};
use hydra::paper_pipeline::SynapsePipelineConfig;
use hydra::paper_service::attest_stopped_public_paper_session;
use hydra::paper_store::{PaperSessionKind, PaperSessionStatus, PaperStore};
use hydra::protective_orders::ProtectiveOrderSpec;
use hydra::qualification::evaluate_and_record_historical_oos;
use hydra::settlement::{ExternalCashFlow, ExternalCashFlowKind, SettlementStore};
use hydra::storage::Storage;
use hydra::synapse_bus::DataProvenance;
use hydra::testnet_qualify::{run_testnet_scenario, TestnetScenarioParams};
use hydra::treasury::{EngineSignerAuthority, TreasuryStore};
use hydra::trusted_evidence::TrustStore;
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

// Well-known non-secret test key for offline cryptographic fixture verification only.
const TEST_SECP256K1_KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

#[derive(Default)]
struct ProdFixtureState {
    bars: BTreeMap<String, Vec<Candle>>,
    mids: BTreeMap<String, f64>,
    equity_usd: f64,
    next_oid: u64,
    next_tid: u64,
    positions: Vec<VenuePosition>,
    stops: Vec<ProtectiveOrderSpec>,
    fills: Vec<ExchangeFill>,
    fundings: Vec<FundingPayment>,
    cash_flows: Vec<ExternalCashFlow>,
    open_orders: Vec<ExchangeOrderSnapshot>,
    entry_submissions: usize,
    close_submissions: usize,
    fail_funding_api: bool,
    hold_residual_on_close: bool,
}

#[derive(Clone)]
struct ControlledProdVenue {
    st: Arc<Mutex<ProdFixtureState>>,
    pilot_cell: Arc<Mutex<Option<PilotAuthorityCell>>>,
    account: String,
    signer: String,
    production_flag: bool,
}

impl ControlledProdVenue {
    fn new(
        st: Arc<Mutex<ProdFixtureState>>,
        account: &str,
        signer: &str,
        production_flag: bool,
    ) -> Self {
        Self {
            st,
            pilot_cell: Arc::new(Mutex::new(None)),
            account: account.to_string(),
            signer: signer.to_string(),
            production_flag,
        }
    }
}

#[async_trait]
impl VenueAdapter for ControlledProdVenue {
    fn kind(&self) -> VenueKind {
        VenueKind::Hyperliquid
    }
    fn is_production_venue(&self) -> bool {
        self.production_flag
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
        Ok(MarketSnapshot {
            venue: "hyperliquid".into(),
            symbol: symbol.into(),
            mid,
            bid: Some(mid * 0.9999),
            ask: Some(mid * 1.0001),
            spread_bps: Some(2.0),
            l2_depth_usd: Some(500_000.0),
            funding_bps_1h: Some(0.5),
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
            g.mids.get(&intent.symbol).copied().unwrap_or(50_000.0)
        };
        let fill_px = intent.limit_price.unwrap_or(mid);
        if self.production_flag && !intent.reduce_only {
            let cell = self.pilot_cell.lock().unwrap().clone();
            let notional = Decimal::try_from(fill_px * intent.size)?;
            let fee = (notional * Decimal::new(5, 4)).round_dp(6);
            let ctx = EntryMutationContext {
                production: true,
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
            // Double pre-sign and pre-send production authority enforcement
            let auth_ts = Utc::now().timestamp_millis();
            require_entry_mutation_authority(cell.as_ref(), &ctx, auth_ts)?;
            require_entry_mutation_authority(cell.as_ref(), &ctx, auth_ts)?;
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
        let fee_usd = Decimal::new(25, 2);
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
            if !g.hold_residual_on_close {
                g.positions
                    .retain(|p| !p.symbol.eq_ignore_ascii_case(&intent.symbol));
            }
        }
        g.fills.push(ExchangeFill {
            fill_id: format!("prod-tid-{tid}"),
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
                amount: fee_usd,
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
                message: "controlled production fixture fill".into(),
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
            let liq_px = Decimal::try_from(mark * 0.65).ok().map(|d| d.round_dp(2));
            pos_ev.push(PositionEvidence {
                symbol: p.symbol.clone(),
                signed_size: Decimal::try_from(p.size).unwrap_or(Decimal::ONE),
                entry_price: Decimal::try_from(p.entry_price).unwrap_or(Decimal::ONE),
                notional: ntl,
                liquidation_px: liq_px,
                leverage: Some(Decimal::ONE),
                margin_used: Some(ntl),
            });
        }
        let eq = Decimal::try_from(g.equity_usd).unwrap_or(Decimal::from(10_000u32));
        Ok(AccountExposureEvidence {
            account: self.account.clone(),
            venue: "hyperliquid".into(),
            environment: if self.production_flag {
                "mainnet".into()
            } else {
                "testnet".into()
            },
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
    async fn order_status_observation(&self, intent: &OrderIntent) -> anyhow::Result<Observation> {
        let g = self.st.lock().unwrap();
        let now_ms = Utc::now().timestamp_millis();
        let matched = g
            .fills
            .iter()
            .find(|f| f.client_order_id.as_deref() == Some(intent.id.as_str()));
        let outcome = if let Some(f) = matched {
            Outcome::Order(Box::new(hydra::order_status::OrderState {
                order_id: f.order_id.to_string(),
                cloid: intent.id.clone(),
                symbol: f.symbol.clone(),
                buy: f.side == FillSide::Buy,
                reduce_only: intent.reduce_only,
                original_size: f.quantity,
                remaining_size: Decimal::ZERO,
                limit_price: f.price,
                order_type: "Limit".into(),
                tif: Some("Ioc".into()),
                status: "filled".into(),
                order_time_ms: f.timestamp_ms,
                status_time_ms: f.timestamp_ms,
            }))
        } else {
            Outcome::Missing
        };
        Ok(Observation {
            id: uuid::Uuid::new_v4().to_string(),
            intent_id: intent.id.clone(),
            account: self.account.clone(),
            venue: "hyperliquid".into(),
            environment: "mainnet".into(),
            requested_cloid: intent.id.clone(),
            acquired_started_ms: now_ms,
            acquired_finished_ms: now_ms,
            outcome,
        })
    }
    async fn open_exchange_orders(&self) -> anyhow::Result<Vec<ExchangeOrderSnapshot>> {
        Ok(self.st.lock().unwrap().open_orders.clone())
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
        let g = self.st.lock().unwrap();
        anyhow::ensure!(!g.fail_funding_api, "injected funding endpoint failure");
        Ok(g.fundings.clone())
    }
    async fn fetch_account_cash_flows(
        &self,
        _start_ms: i64,
        _end_ms: i64,
    ) -> anyhow::Result<Vec<ExternalCashFlow>> {
        Ok(self.st.lock().unwrap().cash_flows.clone())
    }
    async fn list_protective_stops(&self) -> anyhow::Result<Vec<ProtectiveOrderSpec>> {
        Ok(self.st.lock().unwrap().stops.clone())
    }
    async fn place_protective_stop(
        &self,
        spec: &ProtectiveOrderSpec,
    ) -> anyhow::Result<ProtectiveOrderSpec> {
        let mut g = self.st.lock().unwrap();
        g.next_oid += 1;
        let mut p = spec.clone();
        p.exchange_oid = Some(g.next_oid);
        g.stops.push(p.clone());
        Ok(p)
    }
    async fn cancel_protective_stop(
        &self,
        symbol: &str,
        exchange_oid: Option<u64>,
        cloid: &str,
    ) -> anyhow::Result<()> {
        let mut g = self.st.lock().unwrap();
        g.stops.retain(|s| {
            !(s.symbol.eq_ignore_ascii_case(symbol)
                && (exchange_oid.is_some() && s.exchange_oid == exchange_oid || s.cloid == cloid))
        });
        Ok(())
    }
    async fn instrument_constraints(
        &self,
    ) -> anyhow::Result<BTreeMap<String, InstrumentOrderConstraints>> {
        Ok(BTreeMap::from([
            (
                "BTC".into(),
                InstrumentOrderConstraints {
                    symbol: "BTC".into(),
                    tick_size: Decimal::new(1, 1),
                    lot_size: Decimal::new(1, 4),
                    min_notional_usd: Decimal::from(10u32),
                    max_leverage: Decimal::from(20u32),
                },
            ),
            (
                "ETH".into(),
                InstrumentOrderConstraints {
                    symbol: "ETH".into(),
                    tick_size: Decimal::new(1, 1),
                    lot_size: Decimal::new(1, 4),
                    min_notional_usd: Decimal::from(10u32),
                    max_leverage: Decimal::from(20u32),
                },
            ),
        ]))
    }
}

fn trending_candles(start_px: f64, step: f64, n: usize, start_ms: i64) -> Vec<Candle> {
    let base = DateTime::from_timestamp_millis(start_ms).unwrap();
    (0..n)
        .map(|i| {
            let px = start_px + (i as f64) * step;
            Candle {
                ts: base + Duration::minutes(i as i64),
                open: px * 0.999,
                high: px * 1.002,
                low: px * 0.998,
                close: px,
                volume: 3_000.0,
            }
        })
        .collect()
}

fn build_qualifying_dataset() -> MultiMarketDataset {
    let base = DateTime::from_timestamp_millis(1_700_000_000_000).unwrap();
    let mut bars = Vec::with_capacity(160);
    let mut px = 100.0f64;
    for i in 0..160usize {
        let phase = i % 32;
        let next = if phase < 18 { px * 1.015 } else { px * 0.972 };
        bars.push(Candle {
            ts: base + Duration::hours(i as i64),
            open: px,
            high: px.max(next) * 1.002,
            low: px.min(next) * 0.998,
            close: next,
            volume: 100_000.0,
        });
        px = next;
    }
    MultiMarketDataset {
        bars_by_symbol: BTreeMap::from([("BTC".into(), bars)]),
        specs: BTreeMap::from([(
            "BTC".into(),
            InstrumentSpec {
                symbol: "BTC".into(),
                max_leverage: 10.0,
                maintenance_margin_rate: 0.05,
                min_notional_usd: 10.0,
            },
        )]),
        funding_bps_1h: BTreeMap::new(),
        outage_windows: Vec::new(),
    }
}

async fn setup_isolated_trust_and_treasury(
    root: &std::path::Path,
    u_cfg: &UnifiedStrategyConfig,
) -> (
    TrustStore,
    TreasuryStore,
    String,
    String,
    std::path::PathBuf,
) {
    let signer_auth = EngineSignerAuthority::from_test_fixture(
        "0x4444444444444444444444444444444444444444",
        TEST_SECP256K1_KEY,
    )
    .unwrap();
    let account = signer_auth.wallet_address().to_string();
    let signer = signer_auth.signer_address().to_string();

    let treas_dir = root.join("treasury");
    let treas = TreasuryStore::new(treas_dir.clone());
    let _saved_prof = treas
        .save_offering(&account, TEST_SECP256K1_KEY, true, true)
        .unwrap();
    #[cfg(not(windows))]
    {
        // Prove Linux fails closed on unencrypted PosixOwnerOnlyFile BEFORE patching test fixture
        assert!(!_saved_prof.protection_backend.is_encrypted_at_rest());
        let lim = pilot_limits(&account);
        let raw_err = hydra::live_gate::authorize_restricted_mainnet_pilot(
            hydra::live_gate::MainnetPilotRequest {
                trust_store: &TrustStore::at_root(root.join("trust_precheck")),
                strategy_config_sha3: &u_cfg.config_sha3().unwrap(),
                risk_policy_sha3: &SovereignRiskPolicy::default().policy_sha3().unwrap(),
                limits: lim.clone(),
                owner_consent_statement: &restricted_pilot_consent_text(&lim),
                adapter_account: &account,
                engine_signer: &signer,
                treasury_profile: Some(&_saved_prof),
                treasury_key_present: true,
                emergency_suspended: false,
                now_ms: Utc::now().timestamp_millis(),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(raw_err.contains("not encrypted at rest"), "{raw_err}");

        // Patch isolated temp profile only so cross-platform Linux activation & settlement assertions execute
        let prof_path = treas_dir.join("treasury-profile.json");
        let mut val: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&prof_path).unwrap()).unwrap();
        val["protection_backend"] = serde_json::json!("windows_dpapi_current_user");
        std::fs::write(&prof_path, serde_json::to_vec_pretty(&val).unwrap()).unwrap();
    }

    let cfg_path = root.join("strategy_cfg.json");
    std::fs::write(&cfg_path, serde_json::to_vec_pretty(u_cfg).unwrap()).unwrap();

    let trust = TrustStore::at_root(root.join("trust"));
    let (verdict, _) =
        evaluate_and_record_historical_oos(&build_qualifying_dataset(), u_cfg, 3, 2, Some(&trust))
            .unwrap();
    assert!(matches!(
        verdict,
        hydra::qualification::StrategyAcceptanceVerdict::EligibleForMonitoredPilot { .. }
    ));

    let pdb = PaperStore::open(root.join("paper_pub.db")).unwrap();
    let sess = pdb
        .create_session(
            PaperSessionKind::PublicPaper,
            "E2E Paper Proof",
            SynapsePipelineConfig::default(),
        )
        .unwrap();
    let mut pipe = pdb.load_pipeline(&sess.session_id).unwrap();
    let fixture_at = Utc::now().timestamp_millis() - 1000;
    for fixture_cycle in 0..3 {
        let prev_ev = pipe.bus.total_published();
        let prev_closed = pipe.ledger.closed_trades.len();
        let sum = pipe.run_deterministic_demo_step().unwrap();
        let evs: Vec<_> = pipe
            .bus
            .all_chronological()
            .filter(|e| e.event_id > prev_ev)
            .cloned()
            .collect();
        let marks = BTreeMap::from([("BTC".into(), Decimal::from(65_000u32))]);
        let observations = serde_json::json!([{
            "symbol": "BTC", "mark_px": 65000,
            "freshness": { "mark": { "updated_at_ms": fixture_at + fixture_cycle, "is_stale": false } }
        }]);
        pdb.commit_cycle(
            &sess.session_id,
            &pipe,
            &sum,
            prev_closed,
            &evs,
            &marks,
            DataProvenance::AuthoritativeExchange,
            Some(&observations.to_string()),
        )
        .unwrap();
    }
    pdb.set_status(&sess.session_id, PaperSessionStatus::Stopped, None)
        .unwrap();
    attest_stopped_public_paper_session(&pdb, &sess.session_id, 0, &trust).unwrap();

    let tn_state = Arc::new(Mutex::new(ProdFixtureState {
        bars: BTreeMap::from([(
            "BTC".into(),
            trending_candles(60_000.0, 200.0, 18, 1_700_200_000_000),
        )]),
        mids: BTreeMap::from([("BTC".into(), 63_400.0)]),
        equity_usd: 1_000.0,
        next_oid: 100,
        next_tid: 100,
        ..Default::default()
    }));
    let tn_venue: Arc<dyn VenueAdapter> =
        Arc::new(ControlledProdVenue::new(tn_state, &account, &signer, false));
    let rep = run_testnet_scenario(
        &TestnetScenarioParams {
            account: account.clone(),
            signer: signer.clone(),
            symbol: "BTC".into(),
            requested_max_notional_usd: 25.0,
            trust_fingerprint: "e2e-testnet-fp".into(),
        },
        tn_venue,
        &root.join("tn_tmp"),
        &trust,
        None,
    )
    .await
    .unwrap();
    assert!(rep.scenario_passed);

    (trust, treas, account, signer, cfg_path)
}

fn pilot_limits(account: &str) -> MonitoredPilotLimits {
    MonitoredPilotLimits {
        wallet_address: account.to_string(),
        allowed_instruments: BTreeSet::from(["BTC".into(), "ETH".into()]),
        qualified_strategy_id: "adaptive_ema_anchor".into(),
        strategy_registry_version: hydra::fang_engine::REGISTRY_VERSION.into(),
        max_allocated_capital_usd: Decimal::from(2_000u32),
        max_order_notional_usd: Decimal::from(1_600u32),
        max_position_notional_usd: Some(Decimal::from(1_600u32)),
        max_aggregate_exposure_usd: Decimal::from(2_500u32),
        max_concurrent_positions: 1,
        max_leverage: Decimal::from(2u32),
        max_daily_loss_usd: Decimal::from(100u32),
        max_session_loss_usd: Decimal::from(50u32),
        max_drawdown_ratio: Decimal::new(10, 2),
        permitted_order_types: BTreeSet::from([
            PilotOrderType::LimitIoc,
            PilotOrderType::NativeReduceOnlyStop,
        ]),
        pilot_session_duration_secs: 3_600,
        operator_supervision_lease_secs: 60,
    }
}

async fn wait_for_ipc_online(
    root: &std::path::Path,
    engine_id: &str,
    worker_handle: &mut tokio::task::JoinHandle<anyhow::Result<u64>>,
) -> hydra::engine_ipc::EngineControlResponse {
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(12);
    loop {
        if worker_handle.is_finished() {
            let res = worker_handle.await;
            panic!("engine worker {engine_id} exited prematurely before IPC online: {res:?}");
        }
        if let Ok(resp) = EngineIpcClient::send_command(
            root,
            engine_id,
            EngineIpcClient::next_nonce(),
            EngineControlCommand::GetState,
        ) {
            return resp;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "timed out waiting for engine IPC {engine_id}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    }
}

#[tokio::test]
async fn end_to_end_supervised_pilot_activation_execution_settlement_cognition_limits_and_controlled_close(
) {
    let tmp = tempfile::tempdir().unwrap();
    let u_cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::AdaptiveEmaAnchor],
        ..Default::default()
    };
    let (trust, _treas, account, signer, cfg_path) =
        setup_isolated_trust_and_treasury(tmp.path(), &u_cfg).await;

    let work_root = tmp.path().join("worker");
    let db_path = work_root.join("engine.db");
    let mut cfg = AppConfig::from_embedded_defaults(&work_root).unwrap();
    cfg.live_trading = true;
    cfg.hl_account_address = Some(account.clone());
    cfg.risk.max_notional_per_market_usd = 5_000.0;
    cfg.risk.max_open_exposure_pct = 80.0;

    let now_ms = Utc::now().timestamp_millis();
    let v_state = Arc::new(Mutex::new(ProdFixtureState {
        bars: BTreeMap::from([
            (
                "BTC".into(),
                trending_candles(60_000.0, 220.0, 18, now_ms - 2_000_000),
            ),
            (
                "ETH".into(),
                trending_candles(3_000.0, 12.0, 18, now_ms - 2_000_000),
            ),
        ]),
        mids: BTreeMap::from([("BTC".into(), 63_740.0), ("ETH".into(), 3_204.0)]),
        equity_usd: 10_000.0,
        next_oid: 1_000,
        next_tid: 2_000,
        ..Default::default()
    }));
    let venue = ControlledProdVenue::new(v_state.clone(), &account, &signer, true);

    let stop = Arc::new(AtomicBool::new(false));
    let w_cfg = EngineWorkerConfig {
        network: hydra::treasury::TradingNetwork::Mainnet,
        root: work_root.clone(),
        db_path: db_path.clone(),
        engine_id: "e2e-pilot".into(),
        symbols: vec!["BTC".into(), "ETH".into()],
        poll_interval_ms: 200,
        max_ticks: None,
        strategy_config: Some(cfg_path),
        offline_fixture: false,
        pilot_capable: true,
        supervisor_pid: Some(std::process::id()),
        supervisor_heartbeat_timeout_ms: 15_000,
        trust_store_root: Some(tmp.path().join("trust")),
        treasury_root: Some(tmp.path().join("treasury")),
    };

    let stop_bg = stop.clone();
    let mut worker_handle = tokio::spawn(async move {
        run_headless_engine_worker_with_venues(w_cfg, cfg, vec![Box::new(venue)], stop_bg).await
    });

    // 1. Boots into OBSERVATION with zero orders
    let boot = wait_for_ipc_online(&work_root, "e2e-pilot", &mut worker_handle).await;
    assert_eq!(boot.mode, "OBSERVATION");
    assert!(!boot.pilot_active);
    assert_eq!(boot.supervisor_pid, Some(std::process::id()));
    assert!(boot.supervisor_alive);
    tokio::time::sleep(std::time::Duration::from_millis(450)).await;
    assert_eq!(v_state.lock().unwrap().entry_submissions, 0);

    // 2. Heartbeat & ActivateRestrictedPilot (must succeed without deadlock)
    let hb = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::SupervisorHeartbeat {
            supervisor_pid: std::process::id(),
        },
    )
    .unwrap();
    assert!(hb.ok);

    let limits = pilot_limits(&account);
    let consent = restricted_pilot_consent_text(&limits);
    let act = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ActivateRestrictedPilot {
            limits: limits.clone(),
            owner_consent_statement: consent,
            expected_strategy_config_sha3: u_cfg.config_sha3().unwrap(),
            expected_risk_policy_sha3: boot.deployed_risk_policy_sha3.clone(),
        },
    )
    .unwrap();
    assert!(act.ok, "expected activation success, got: {}", act.message);
    assert!(act.pilot_active);
    assert_eq!(act.mode, "RESTRICTED_PILOT");
    let sid = act.active_pilot_session_id.expect("active session id");

    // 3. Wait for bounded entry execution & max_concurrent_positions == 1 enforcement
    let exec_deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(6);
    loop {
        let ready = {
            let g = v_state.lock().unwrap();
            if g.entry_submissions >= 1 && !g.stops.is_empty() {
                assert!(
                    g.positions.len() <= 1,
                    "max_concurrent_positions=1 violated: {:?}",
                    g.positions.len()
                );
                true
            } else {
                false
            }
        };
        if ready {
            break;
        }
        if tokio::time::Instant::now() >= exec_deadline {
            let cur_st = EngineIpcClient::send_command(
                &work_root,
                "e2e-pilot",
                EngineIpcClient::next_nonce(),
                EngineControlCommand::GetState,
            );
            let db_st = Storage::open(&db_path).ok();
            let err_rows: Option<Vec<(String, String)>> = db_st.as_ref().and_then(|s| {
                s.with_conn(|c| {
                    let mut stmt =
                        c.prepare("SELECT kind, message FROM errors ORDER BY id DESC LIMIT 10")?;
                    let rows = stmt
                        .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
                    Ok::<_, anyhow::Error>(rows.filter_map(Result::ok).collect::<Vec<_>>())
                })
                .ok()
            });
            let (entries, stops) = {
                let g = v_state.lock().unwrap();
                (g.entry_submissions, g.stops.len())
            };
            stop.store(true, Ordering::SeqCst);
            panic!(
                "timed out waiting for bounded pilot entry + native stop; entries={entries} stops={stops} st={cur_st:?} errors={err_rows:?}"
            );
        }
        tokio::time::sleep(std::time::Duration::from_millis(120)).await;
    }

    // Renew supervision lease & confirm live telemetry updated
    let wrong_session = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::RenewPilotSupervision {
            session_id: "unrelated-session".into(),
        },
    )
    .unwrap();
    assert!(!wrong_session.ok);
    assert!(wrong_session.message.contains("session_id mismatch"));
    let ren = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::RenewPilotSupervision {
            session_id: sid.clone(),
        },
    )
    .unwrap();
    assert!(ren.ok, "renew failed: {}", ren.message);
    assert_eq!(ren.active_pilot_session_id.as_deref(), Some(sid.as_str()));

    // Push an unattributed manual fill to verify COGNITION excludes unattributed while attributing known trade
    {
        let mut g = v_state.lock().unwrap();
        g.next_oid += 1;
        g.next_tid += 1;
        let oid = g.next_oid;
        let tid = g.next_tid;
        g.fills.push(ExchangeFill {
            fill_id: format!("manual-unattr-{tid}"),
            order_id: oid,
            client_order_id: None,
            symbol: "ETH".into(),
            side: FillSide::Buy,
            quantity: Decimal::new(1, 2),
            price: Decimal::from(3_200u32),
            closed_pnl_usdc: Some(Decimal::from(5u32)),
            pnl_convention: PnlConvention::BeforeFees,
            fee: Some(TokenAmount {
                token: "USDC".into(),
                amount: Decimal::new(2, 2),
            }),
            timestamp_ms: Utc::now().timestamp_millis(),
        });
    }
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let st_mid = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::GetState,
    )
    .unwrap();
    assert!(st_mid.settled_fills_count >= 1);

    // Revoked qualifying evidence detaches the session without flattening positions.
    let binding =
        hydra::trusted_evidence::DeploymentBinding::current(&u_cfg.config_sha3().unwrap());
    let readiness = trust.readiness(&binding, Utc::now().timestamp_millis());
    let evidence_id = readiness.statuses[0].record_id.as_deref().unwrap();
    trust.revoke(evidence_id).unwrap();
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let state = EngineIpcClient::send_command(
            &work_root,
            "e2e-pilot",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::GetState,
        )
        .unwrap();
        if !state.pilot_active
            && state.recent_decisions.iter().any(|decision| {
                decision.reason == "Qualification evidence for this session was revoked."
            })
        {
            break;
        }
        assert!(
            tokio::time::Instant::now() < deadline,
            "evidence revocation was not applied"
        );
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert!(!v_state.lock().unwrap().positions.is_empty());

    // 4. Explicit revoke remains acknowledged, and invalid close confirmation is rejected.
    let rev = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::RevokePilot {
            reason: "e2e operator revoke".into(),
        },
    )
    .unwrap();
    assert!(rev.ok);
    assert!(!rev.pilot_active);

    let wrong_close = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ControlledCloseAndShutdown {
            confirmation: "WRONG".into(),
        },
    )
    .unwrap();
    assert!(!wrong_close.ok);

    // 5. Confirmed ControlledCloseAndShutdown -> reduce_only flatten, stop cleanup, clean exit
    let close_ok = EngineIpcClient::send_command(
        &work_root,
        "e2e-pilot",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ControlledCloseAndShutdown {
            confirmation: CONTROLLED_CLOSE_CONFIRMATION.into(),
        },
    )
    .unwrap();
    assert!(close_ok.ok);
    assert!(close_ok.controlled_close_requested);

    let ticks_done = tokio::time::timeout(std::time::Duration::from_secs(10), worker_handle)
        .await
        .expect("worker shutdown timeout")
        .unwrap()
        .unwrap();
    assert!(ticks_done >= 1);
    assert!(
        v_state.lock().unwrap().positions.is_empty(),
        "ControlledCloseAndShutdown must flatten all open venue positions"
    );
    assert!(
        v_state.lock().unwrap().close_submissions >= 1,
        "expected reduce_only close submission"
    );
    let storage = Storage::open(&db_path).unwrap();
    let sstore = SettlementStore::open(storage, &account).unwrap();
    let (fills_n, fees, _) = sstore.summary_totals().unwrap();
    assert!(fills_n >= 2 && fees > Decimal::ZERO);
    // Unattributed manual fill must NOT enter attributable COGNITION ledger learning samples
    let eng_samples = sstore.emitted_learning_outcomes().unwrap_or_default();
    assert!(
        eng_samples
            .iter()
            .all(|s| s.owner_strategy != "unattributed" && !s.owner_strategy.is_empty()),
        "unattributed fills must stay excluded from COGNITION learning"
    );
}

#[tokio::test]
async fn pilot_activation_refuses_unsupervised_non_pilot_wrong_consent_digest_and_suspended() {
    let tmp = tempfile::tempdir().unwrap();
    let u_cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::AdaptiveEmaAnchor],
        ..Default::default()
    };
    let (_trust, _treas, account, signer, cfg_path) =
        setup_isolated_trust_and_treasury(tmp.path(), &u_cfg).await;
    let limits = pilot_limits(&account);
    let consent = restricted_pilot_consent_text(&limits);
    let risk_sha = SovereignRiskPolicy::default().policy_sha3().unwrap();
    let strat_sha = u_cfg.config_sha3().unwrap();

    // Case A: Unsupervised worker (supervisor_pid = None) rejects both SupervisorHeartbeat & ActivateRestrictedPilot
    {
        let wr = tmp.path().join("unsup");
        let db = wr.join("eng.db");
        let mut cfg = AppConfig::from_embedded_defaults(&wr).unwrap();
        cfg.live_trading = true;
        cfg.hl_account_address = Some(account.clone());
        let st = Arc::new(Mutex::new(ProdFixtureState {
            bars: BTreeMap::from([(
                "BTC".into(),
                trending_candles(
                    60_000.0,
                    100.0,
                    18,
                    Utc::now().timestamp_millis() - 2_000_000,
                ),
            )]),
            mids: BTreeMap::from([("BTC".into(), 61_700.0)]),
            equity_usd: 10_000.0,
            ..Default::default()
        }));
        let venue = ControlledProdVenue::new(st, &account, &signer, true);
        let stop = Arc::new(AtomicBool::new(false));
        let wcfg = EngineWorkerConfig {
            network: hydra::treasury::TradingNetwork::Mainnet,
            root: wr.clone(),
            db_path: db,
            engine_id: "unsup".into(),
            symbols: vec!["BTC".into()],
            poll_interval_ms: 200,
            max_ticks: None,
            strategy_config: Some(cfg_path.clone()),
            offline_fixture: false,
            pilot_capable: true,
            supervisor_pid: None,
            supervisor_heartbeat_timeout_ms: 10_000,
            trust_store_root: Some(tmp.path().join("trust")),
            treasury_root: Some(tmp.path().join("treasury")),
        };
        let s2 = stop.clone();
        let mut h = tokio::spawn(async move {
            run_headless_engine_worker_with_venues(wcfg, cfg, vec![Box::new(venue)], s2).await
        });
        let _ = wait_for_ipc_online(&wr, "unsup", &mut h).await;
        let hb = EngineIpcClient::send_command(
            &wr,
            "unsup",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::SupervisorHeartbeat {
                supervisor_pid: std::process::id(),
            },
        )
        .unwrap();
        assert!(
            !hb.ok,
            "unsupervised worker must reject SupervisorHeartbeat"
        );

        let act = EngineIpcClient::send_command(
            &wr,
            "unsup",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::ActivateRestrictedPilot {
                limits: limits.clone(),
                owner_consent_statement: consent.clone(),
                expected_strategy_config_sha3: strat_sha.clone(),
                expected_risk_policy_sha3: risk_sha.clone(),
            },
        )
        .unwrap();
        assert!(
            !act.ok,
            "unsupervised worker must refuse ActivateRestrictedPilot"
        );
        stop.store(true, Ordering::SeqCst);
        let _ = h.await;
    }

    // Case B: Non-pilot-capable worker refuses ActivateRestrictedPilot
    {
        let wr = tmp.path().join("nonpilot");
        let db = wr.join("eng.db");
        let cfg = AppConfig::from_embedded_defaults(&wr).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let st = Arc::new(Mutex::new(ProdFixtureState {
            bars: BTreeMap::from([(
                "BTC".into(),
                trending_candles(
                    60_000.0,
                    100.0,
                    18,
                    Utc::now().timestamp_millis() - 2_000_000,
                ),
            )]),
            mids: BTreeMap::from([("BTC".into(), 61_700.0)]),
            equity_usd: 10_000.0,
            ..Default::default()
        }));
        let venue = ControlledProdVenue::new(st, &account, &signer, false);
        let wcfg = EngineWorkerConfig {
            network: hydra::treasury::TradingNetwork::Mainnet,
            root: wr.clone(),
            db_path: db,
            engine_id: "nonpilot".into(),
            symbols: vec!["BTC".into()],
            poll_interval_ms: 200,
            max_ticks: None,
            strategy_config: Some(cfg_path.clone()),
            offline_fixture: false,
            pilot_capable: false,
            supervisor_pid: Some(std::process::id()),
            supervisor_heartbeat_timeout_ms: 10_000,
            trust_store_root: Some(tmp.path().join("trust")),
            treasury_root: Some(tmp.path().join("treasury")),
        };
        let s2 = stop.clone();
        let mut h = tokio::spawn(async move {
            run_headless_engine_worker_with_venues(wcfg, cfg, vec![Box::new(venue)], s2).await
        });
        let _ = wait_for_ipc_online(&wr, "nonpilot", &mut h).await;
        let act = EngineIpcClient::send_command(
            &wr,
            "nonpilot",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::ActivateRestrictedPilot {
                limits: limits.clone(),
                owner_consent_statement: consent.clone(),
                expected_strategy_config_sha3: strat_sha.clone(),
                expected_risk_policy_sha3: risk_sha.clone(),
            },
        )
        .unwrap();
        assert!(!act.ok);
        stop.store(true, Ordering::SeqCst);
        let _ = h.await;
    }

    // Case C: Wrong consent, wrong digest, and EmergencySuspend all fail closed
    {
        let wr = tmp.path().join("badargs");
        let db = wr.join("eng.db");
        let mut cfg = AppConfig::from_embedded_defaults(&wr).unwrap();
        cfg.live_trading = true;
        cfg.hl_account_address = Some(account.clone());
        let st = Arc::new(Mutex::new(ProdFixtureState {
            bars: BTreeMap::from([(
                "BTC".into(),
                trending_candles(
                    60_000.0,
                    100.0,
                    18,
                    Utc::now().timestamp_millis() - 2_000_000,
                ),
            )]),
            mids: BTreeMap::from([("BTC".into(), 61_700.0)]),
            equity_usd: 10_000.0,
            ..Default::default()
        }));
        let venue = ControlledProdVenue::new(st, &account, &signer, true);
        let stop = Arc::new(AtomicBool::new(false));
        let wcfg = EngineWorkerConfig {
            network: hydra::treasury::TradingNetwork::Mainnet,
            root: wr.clone(),
            db_path: db,
            engine_id: "badargs".into(),
            symbols: vec!["BTC".into()],
            poll_interval_ms: 200,
            max_ticks: None,
            strategy_config: Some(cfg_path),
            offline_fixture: false,
            pilot_capable: true,
            supervisor_pid: Some(std::process::id()),
            supervisor_heartbeat_timeout_ms: 10_000,
            trust_store_root: Some(tmp.path().join("trust")),
            treasury_root: Some(tmp.path().join("treasury")),
        };
        let s2 = stop.clone();
        let mut h = tokio::spawn(async move {
            run_headless_engine_worker_with_venues(wcfg, cfg, vec![Box::new(venue)], s2).await
        });
        let _ = wait_for_ipc_online(&wr, "badargs", &mut h).await;

        let r1 = EngineIpcClient::send_command(
            &wr,
            "badargs",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::ActivateRestrictedPilot {
                limits: limits.clone(),
                owner_consent_statement: "wrong consent".into(),
                expected_strategy_config_sha3: strat_sha.clone(),
                expected_risk_policy_sha3: risk_sha.clone(),
            },
        )
        .unwrap();
        assert!(!r1.ok);

        let r2 = EngineIpcClient::send_command(
            &wr,
            "badargs",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::ActivateRestrictedPilot {
                limits: limits.clone(),
                owner_consent_statement: consent.clone(),
                expected_strategy_config_sha3: "00".repeat(32),
                expected_risk_policy_sha3: risk_sha.clone(),
            },
        )
        .unwrap();
        assert!(!r2.ok);

        let _ = EngineIpcClient::send_command(
            &wr,
            "badargs",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::EmergencySuspend {
                reason: "suspend check".into(),
            },
        )
        .unwrap();
        let r3 = EngineIpcClient::send_command(
            &wr,
            "badargs",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::ActivateRestrictedPilot {
                limits,
                owner_consent_statement: consent,
                expected_strategy_config_sha3: strat_sha,
                expected_risk_policy_sha3: risk_sha,
            },
        )
        .unwrap();
        assert!(!r3.ok);
        stop.store(true, Ordering::SeqCst);
        let _ = h.await;
    }
}

#[tokio::test]
async fn watchdog_death_or_stale_heartbeat_revokes_pilot_and_fault_matrix_holds_unresolved_state() {
    let tmp = tempfile::tempdir().unwrap();
    let u_cfg = UnifiedStrategyConfig {
        enabled_families: vec![StrategyFamily::AdaptiveEmaAnchor],
        ..Default::default()
    };
    let (_trust, _treas, account, signer, cfg_path) =
        setup_isolated_trust_and_treasury(tmp.path(), &u_cfg).await;

    // 1. Exited supervisor PID + stale supervisor heartbeat immediately revokes live pilot
    let mut dummy_sup = if cfg!(windows) {
        Command::new("powershell")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "Start-Sleep -Seconds 30",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    } else {
        Command::new("sh")
            .args(["-c", "sleep 30"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap()
    };
    let dummy_pid = dummy_sup.id();
    assert!(
        hydra::watchdog::is_process_alive(dummy_pid),
        "dummy supervisor pid={dummy_pid} must be alive right after spawn"
    );

    let wr = tmp.path().join("sup_death");
    let db = wr.join("eng.db");
    let mut cfg = AppConfig::from_embedded_defaults(&wr).unwrap();
    cfg.live_trading = true;
    cfg.hl_account_address = Some(account.clone());
    let now_ms = Utc::now().timestamp_millis();
    let st = Arc::new(Mutex::new(ProdFixtureState {
        bars: BTreeMap::from([(
            "BTC".into(),
            trending_candles(60_000.0, 220.0, 18, now_ms - 2_000_000),
        )]),
        mids: BTreeMap::from([("BTC".into(), 63_740.0)]),
        equity_usd: 10_000.0,
        ..Default::default()
    }));
    let venue = ControlledProdVenue::new(st.clone(), &account, &signer, true);
    let stop = Arc::new(AtomicBool::new(false));
    let wcfg = EngineWorkerConfig {
        network: hydra::treasury::TradingNetwork::Mainnet,
        root: wr.clone(),
        db_path: db.clone(),
        engine_id: "sup-death".into(),
        symbols: vec!["BTC".into()],
        poll_interval_ms: 200,
        max_ticks: None,
        strategy_config: Some(cfg_path.clone()),
        offline_fixture: false,
        pilot_capable: true,
        supervisor_pid: Some(dummy_pid),
        supervisor_heartbeat_timeout_ms: 1_500,
        trust_store_root: Some(tmp.path().join("trust")),
        treasury_root: Some(tmp.path().join("treasury")),
    };
    let s2 = stop.clone();
    let mut h = tokio::spawn(async move {
        run_headless_engine_worker_with_venues(wcfg, cfg, vec![Box::new(venue)], s2).await
    });
    let sup_boot = wait_for_ipc_online(&wr, "sup-death", &mut h).await;
    let hb = EngineIpcClient::send_command(
        &wr,
        "sup-death",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::SupervisorHeartbeat {
            supervisor_pid: dummy_pid,
        },
    )
    .unwrap();
    assert!(
        hb.ok && hb.supervisor_alive,
        "initial supervisor heartbeat failed: {}",
        hb.message
    );
    let limits = pilot_limits(&account);
    let consent = restricted_pilot_consent_text(&limits);
    let act = EngineIpcClient::send_command(
        &wr,
        "sup-death",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::ActivateRestrictedPilot {
            limits,
            owner_consent_statement: consent,
            expected_strategy_config_sha3: u_cfg.config_sha3().unwrap(),
            expected_risk_policy_sha3: sup_boot.deployed_risk_policy_sha3,
        },
    )
    .unwrap();
    assert!(act.ok, "activation failed: {}", act.message);

    // Stop heartbeats, then allow the worker's periodic watchdog check to run.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(8);
    let st_stale = loop {
        let state = EngineIpcClient::send_command(
            &wr,
            "sup-death",
            EngineIpcClient::next_nonce(),
            EngineControlCommand::GetState,
        )
        .unwrap();
        if !state.pilot_active || std::time::Instant::now() >= deadline {
            break state;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    };
    assert!(!st_stale.pilot_active, "stale heartbeat must revoke pilot");
    assert!(
        st_stale.entry_block_reason.contains("watchdog"),
        "expected watchdog block reason, got: {}",
        st_stale.entry_block_reason
    );

    // Kill supervisor child -> confirm supervisor_alive becomes false too
    let _ = dummy_sup.kill();
    let _ = dummy_sup.wait();
    tokio::time::sleep(std::time::Duration::from_millis(350)).await;
    let st_dead = EngineIpcClient::send_command(
        &wr,
        "sup-death",
        EngineIpcClient::next_nonce(),
        EngineControlCommand::GetState,
    )
    .unwrap();
    assert!(!st_dead.supervisor_alive);
    assert!(!st_dead.pilot_active);
    stop.store(true, Ordering::SeqCst);
    let _ = h.await;

    // 2. Funding API failure with open position records durable PendingFundingObligation & holds entries
    let fdir = tmp.path().join("faults");
    std::fs::create_dir_all(&fdir).unwrap();
    let fdb = fdir.join("fault.db");
    let fstore = Storage::open(&fdb).unwrap();
    fstore.migrate().unwrap();
    fstore.bind_trading_account(&account, false).unwrap();
    fstore
        .insert_open_position(&OpenPosition {
            id: 0,
            venue: "hyperliquid".into(),
            symbol: "BTC".into(),
            side: "LONG".into(),
            size: 0.01,
            entry_price: 60_000.0,
            stop_price: None,
            take_profit: None,
            opened_at: Utc::now(),
            strategy: Some("adaptive_ema_anchor".into()),
            trailing_high: None,
        })
        .unwrap();
    fstore
        .reserve_intent(&OrderIntent {
            id: "unresolved-restart-cloid".into(),
            venue: "hyperliquid".into(),
            symbol: "BTC".into(),
            side: Side::Long,
            size: 0.01,
            limit_price: Some(60_000.0),
            stop_price: Some(58_000.0),
            take_profit: Some(64_000.0),
            reduce_only: false,
            source_signal: Some("adaptive_ema_anchor".into()),
            created_at: Utc::now(),
        })
        .unwrap();
    let sstore = SettlementStore::open(fstore.clone(), &account).unwrap();
    let f_state = Arc::new(Mutex::new(ProdFixtureState {
        bars: BTreeMap::from([(
            "BTC".into(),
            trending_candles(60_000.0, 200.0, 18, now_ms - 2_000_000),
        )]),
        mids: BTreeMap::from([("BTC".into(), 63_400.0)]),
        equity_usd: 10_000.0,
        positions: vec![VenuePosition {
            symbol: "BTC".into(),
            size: 0.01,
            entry_price: 60_000.0,
            unrealized_pnl: 0.0,
            leverage: 1.0,
        }],
        cash_flows: vec![ExternalCashFlow {
            cash_flow_id: "dep-1".into(),
            kind: ExternalCashFlowKind::Deposit,
            token: "USDC".into(),
            signed_amount: Decimal::from(500u32),
            timestamp_ms: now_ms,
        }],
        fail_funding_api: true,
        ..Default::default()
    }));
    let mut f_cfg = AppConfig::from_embedded_defaults(&fdir).unwrap();
    f_cfg.live_trading = true;
    f_cfg.hl_account_address = Some(account.clone());
    let f_venue = ControlledProdVenue::new(f_state.clone(), &account, &signer, true);
    let f_auth = hydra::engine_ipc::EngineControlAuthority::new(
        "fault-eng",
        Arc::new(AtomicBool::new(false)),
        Some(fstore.clone()),
    );
    let mut eng = Engine::new_with_venues_scoped(
        f_cfg,
        fstore.clone(),
        vec![Box::new(f_venue)],
        vec!["BTC".into()],
        true,
        None,
        Some(f_auth),
        None,
        Some(u_cfg),
        Some(sstore),
        BTreeMap::new(),
        false,
        Some(&tmp.path().join("treasury")),
    )
    .await
    .unwrap();
    let step_rep = eng.step_once(1).await.unwrap();
    assert!(step_rep.halts_blocked_entries);
    let sstore_check = SettlementStore::open(fstore, &account).unwrap();
    assert!(
        sstore_check.unresolved_pending_funding_count().unwrap() >= 1,
        "funding error with open position must persist PendingFundingObligation"
    );
}

#[test]
fn compiled_binary_subprocess_watchdog_kill_restart_and_budget_exhaustion() {
    let hydra_bin = env!("CARGO_BIN_EXE_hydra");
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("wd_root");
    let db = root.join("engine.db");
    let eid = "subproc-eng";

    let sup = Command::new(hydra_bin)
        .args([
            "--no-banner",
            "watchdog-supervise",
            "--target",
            "engine",
            "--engine-offline-fixture",
            "--root",
            root.to_str().unwrap(),
            "--db",
            db.to_str().unwrap(),
            "--engine-id",
            eid,
            "--interval-s",
            "1",
            "--max-launches",
            "5",
            "--watchdog-heartbeat-ms",
            "10000",
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn hydra watchdog-supervise");
    let sup_pid = sup.id();

    let wait_worker = |seen_pids: &[u32]| -> u32 {
        let dl = std::time::Instant::now() + std::time::Duration::from_secs(35);
        while std::time::Instant::now() < dl {
            if let Ok(resp) = EngineIpcClient::send_command(
                &root,
                eid,
                EngineIpcClient::next_nonce(),
                EngineControlCommand::GetState,
            ) {
                if resp.ok
                    && resp.pid > 0
                    && !seen_pids.contains(&resp.pid)
                    && resp.supervisor_pid == Some(sup_pid)
                {
                    assert_eq!(resp.mode, "OBSERVATION");
                    assert!(!resp.pilot_active);
                    assert!(resp.active_pilot_session_id.is_none());
                    if !seen_pids.is_empty() {
                        let renewal = EngineIpcClient::send_command(
                            &root,
                            eid,
                            EngineIpcClient::next_nonce(),
                            EngineControlCommand::RenewPilotSupervision {
                                session_id: "previous-session".into(),
                            },
                        )
                        .expect("replacement worker should answer through authenticated IPC");
                        assert!(!renewal.ok);
                        assert!(!renewal.pilot_active);
                        assert_eq!(renewal.pid, resp.pid);
                    }
                    return resp.pid;
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        panic!("timed out waiting for new supervised worker (seen={seen_pids:?})");
    };

    // Exhaust WatchdogPolicy::default().max_restarts_in_window (3 restarts => 4 worker launches)
    let mut killed = Vec::new();
    for _ in 0..4 {
        let wp = wait_worker(&killed);
        killed.push(wp);
        kill_pid(wp);
    }

    let out = sup.wait_with_output().expect("wait supervisor");
    assert!(
        out.status.success(),
        "supervisor status failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout_str = String::from_utf8_lossy(&out.stdout);
    let summary: serde_json::Value = serde_json::from_str(stdout_str.trim()).unwrap_or_else(|e| {
        panic!("invalid supervisor JSON summary ({e}): {stdout_str}");
    });
    assert_eq!(summary["launches"].as_u64(), Some(4));
    assert_eq!(summary["restarts"].as_u64(), Some(3));
    assert_eq!(summary["escalated"].as_bool(), Some(true));
}

fn kill_pid(pid: u32) {
    let output = if cfg!(windows) {
        Command::new("taskkill")
            .args(["/F", "/PID", &pid.to_string()])
            .stdin(Stdio::null())
            .output()
    } else {
        Command::new("kill")
            .args(["-KILL", &pid.to_string()])
            .stdin(Stdio::null())
            .output()
    }
    .expect("run supervised worker termination command");
    assert!(
        output.status.success(),
        "failed to terminate supervised worker {pid}: {} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
}
