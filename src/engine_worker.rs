//! Shared headless Engine Worker runner (`--engine-worker`, A08 / TRUE AWAKENING).
//!
//! Used by both `hydra-cockpit --engine-worker` (self-contained standalone Windows binary) and
//! `hydra engine-worker` CLI supervision. Never opens a graphical window and never auto-resumes
//! live entries after a crash or restart.

use crate::adapters::{VenueAdapter, VenuePosition};
use crate::config::AppConfig;
use crate::core::engine::Engine;
use crate::core::{Candle, MarketSnapshot, OrderIntent, OrderResult, VenueKind};
use crate::engine_ipc::{EngineControlAuthority, EngineIpcServer};
use crate::execution_recovery::InstrumentOrderConstraints;
use crate::fang_engine::UnifiedStrategyConfig;
use crate::live_gate::{
    authorize_autonomous_testnet_session, authorize_restricted_mainnet_pilot, ExecutionChannel,
    LiveAuthorizationRequest, MainnetPilotRequest, PilotGrantScope, TestnetSessionRequest,
};
use crate::settlement::SettlementStore;
use crate::storage::Storage;
use crate::treasury::{mask_address, TradingNetwork, TreasuryStore};
use crate::trusted_evidence::TrustStore;
use anyhow::{anyhow, ensure, Context, Result};
use chrono::{Duration as ChronoDuration, Utc};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tokio::time::{sleep, Duration};

const SHADOW_RESEARCH_INTERVAL: Duration = Duration::from_secs(15 * 60);
const SHADOW_RESEARCH_LOAD_RETRY: Duration = Duration::from_secs(60);
const MAX_ACTIVATION_TICK_AGE_MS: i64 = 30_000;

pub(crate) fn activation_tick_is_fresh(last_tick_ms: i64, now_ms: i64) -> bool {
    last_tick_ms > 0
        && (0..=MAX_ACTIVATION_TICK_AGE_MS).contains(&now_ms.saturating_sub(last_tick_ms))
}

#[cfg(test)]
#[test]
fn activation_refuses_stale_missing_and_future_ticks() {
    assert!(activation_tick_is_fresh(1_000, 31_000));
    assert!(!activation_tick_is_fresh(1_000, 31_001));
    assert!(!activation_tick_is_fresh(0, 1_000));
    assert!(!activation_tick_is_fresh(1_001, 1_000));
}

#[derive(Debug, PartialEq, Eq)]
enum ShadowResearchAction {
    Wait,
    Cancel,
    Start,
}

#[derive(Default)]
struct ShadowResearchSchedule {
    session: Option<String>,
    next_due: Option<tokio::time::Instant>,
}

impl ShadowResearchSchedule {
    fn poll(
        &mut self,
        now: tokio::time::Instant,
        session: Option<&str>,
        slow_tick: bool,
        busy: bool,
    ) -> ShadowResearchAction {
        if self.session.as_deref() != session {
            self.session = session.map(str::to_owned);
            self.next_due = session.map(|_| now + SHADOW_RESEARCH_INTERVAL);
            return ShadowResearchAction::Cancel;
        }
        if session.is_none() {
            return ShadowResearchAction::Cancel;
        }
        if slow_tick {
            if busy {
                let retry = now + SHADOW_RESEARCH_LOAD_RETRY;
                self.next_due = self.next_due.map(|due| due.min(retry));
            }
            return ShadowResearchAction::Cancel;
        }
        if !busy && self.next_due.is_some_and(|due| now >= due) {
            self.next_due = Some(now + SHADOW_RESEARCH_INTERVAL);
            return ShadowResearchAction::Start;
        }
        ShadowResearchAction::Wait
    }
}

fn approved_shadow_markets(
    configured: &[String],
    approved: &std::collections::BTreeSet<String>,
) -> Vec<String> {
    configured
        .iter()
        .filter(|symbol| {
            approved
                .iter()
                .any(|market| market.eq_ignore_ascii_case(symbol))
        })
        .cloned()
        .collect()
}

#[cfg(test)]
#[test]
fn shadow_markets_cannot_fall_back_outside_the_grant() {
    let configured = ["BTC".into(), "ETH".into()];
    let approved = std::collections::BTreeSet::from(["eth".into(), "SOL".into()]);
    assert_eq!(approved_shadow_markets(&configured, &approved), ["ETH"]);
    assert!(approved_shadow_markets(&["BTC".into()], &approved).is_empty());
}

#[cfg(test)]
#[test]
fn shadow_research_waits_for_scope_and_engine_capacity() {
    use ShadowResearchAction::{Cancel, Start, Wait};
    let mut schedule = ShadowResearchSchedule::default();
    let now = tokio::time::Instant::now();
    let due = now + SHADOW_RESEARCH_INTERVAL;
    assert_eq!(schedule.poll(now, None, false, false), Cancel);
    assert_eq!(schedule.poll(now, Some("session-a"), false, false), Cancel);
    assert_eq!(schedule.poll(now, Some("session-a"), false, false), Wait);
    assert_eq!(schedule.poll(due, Some("session-a"), true, false), Cancel);
    assert_eq!(schedule.poll(due, Some("session-a"), false, true), Wait);
    assert_eq!(schedule.poll(due, Some("session-a"), false, false), Start);
    assert_eq!(schedule.poll(due, Some("session-b"), false, true), Cancel);
    assert_eq!(schedule.poll(due, Some("session-b"), false, false), Wait);
    assert_eq!(schedule.poll(due, None, false, false), Cancel);
}

#[cfg(test)]
#[test]
fn shadow_research_retries_interrupted_cycle_after_load_cools() {
    use ShadowResearchAction::{Cancel, Start, Wait};
    let mut schedule = ShadowResearchSchedule::default();
    let now = tokio::time::Instant::now();
    let grant = Some("session-a");
    let due = now + SHADOW_RESEARCH_INTERVAL;
    assert_eq!(schedule.poll(now, grant, false, false), Cancel);
    assert_eq!(schedule.poll(due, grant, false, false), Start);

    let interruption = due + Duration::from_secs(1);
    let retry = interruption + SHADOW_RESEARCH_LOAD_RETRY;
    assert_eq!(schedule.poll(interruption, grant, true, true), Cancel);
    assert_eq!(
        schedule.poll(retry - Duration::from_secs(1), grant, false, false),
        Wait
    );
    assert_eq!(schedule.poll(retry, grant, true, false), Cancel);
    assert_eq!(schedule.poll(retry, grant, false, true), Wait);
    assert_eq!(schedule.poll(retry, grant, false, false), Start);
}

#[derive(Debug, Clone)]
pub struct EngineWorkerConfig {
    pub network: TradingNetwork,
    pub root: PathBuf,
    pub db_path: PathBuf,
    pub engine_id: String,
    pub symbols: Vec<String>,
    pub poll_interval_ms: u64,
    pub max_ticks: Option<u64>,
    pub strategy_config: Option<PathBuf>,
    /// Strictly non-production read-only fixture venue for offline watchdog/IPC drills.
    pub offline_fixture: bool,
    /// When true, prepares the live production adapter/account scope & restricted-pilot IPC
    /// activation hook (still boots into `OBSERVATION` with ZERO active live grants).
    pub pilot_capable: bool,
    /// External WatchdogSupervisor PID monitored independently by the worker loop.
    pub supervisor_pid: Option<u32>,
    /// Supervisor heartbeat timeout before the worker revokes active pilot entries.
    pub supervisor_heartbeat_timeout_ms: i64,
    /// Optional custom TrustStore root (defaults to OS user TrustStore when `None`).
    pub trust_store_root: Option<PathBuf>,
    /// Optional custom TreasuryStore root (defaults to OS user DPAPI vault when `None`).
    pub treasury_root: Option<PathBuf>,
}

/// Non-production read-only observation venue (never places orders, no network).
struct OfflineObservationVenue;

#[async_trait::async_trait]
impl VenueAdapter for OfflineObservationVenue {
    fn kind(&self) -> VenueKind {
        VenueKind::Hyperliquid
    }
    fn is_production_venue(&self) -> bool {
        false
    }
    async fn ping(&self) -> Result<()> {
        Ok(())
    }
    async fn snapshot(&self, symbol: &str, _lookback: usize) -> Result<MarketSnapshot> {
        let now = Utc::now();
        let candles: Vec<Candle> = (0..18)
            .map(|i| {
                let px = 50_000.0 + (i as f64) * 5.0;
                Candle {
                    ts: now - ChronoDuration::minutes(18 - i),
                    open: px,
                    high: px * 1.001,
                    low: px * 0.999,
                    close: px,
                    volume: 100.0,
                }
            })
            .collect();
        Ok(MarketSnapshot {
            venue: "hyperliquid".into(),
            symbol: symbol.into(),
            mid: 50_085.0,
            bid: Some(50_080.0),
            ask: Some(50_090.0),
            spread_bps: Some(2.0),
            l2_depth_usd: Some(50_000.0),
            funding_bps_1h: Some(0.5),
            last_update: now,
            observed_exchange_ts_ms: Some(now.timestamp_millis()),
            candles,
            microstructure: None,
        })
    }
    async fn open_positions(&self) -> Result<Vec<VenuePosition>> {
        Ok(Vec::new())
    }
    async fn submit_order(&self, intent: &OrderIntent) -> Result<OrderResult> {
        Ok(OrderResult {
            intent_id: intent.id.clone(),
            accepted: false,
            venue_order_id: None,
            filled_size: 0.0,
            avg_fill_price: None,
            message: "offline observation fixture never submits orders".into(),
        })
    }
    async fn close_position(
        &self,
        _symbol: &str,
        _size: f64,
        _side_is_buy_to_close: bool,
    ) -> Result<OrderResult> {
        anyhow::bail!("offline observation fixture never closes positions")
    }
    async fn account_equity_usd(&self) -> Result<f64> {
        Ok(10_000.0)
    }
    async fn instrument_constraints(&self) -> Result<BTreeMap<String, InstrumentOrderConstraints>> {
        Ok(BTreeMap::new())
    }
}

pub async fn run_headless_engine_worker(
    worker_cfg: EngineWorkerConfig,
    stop: Arc<AtomicBool>,
) -> Result<u64> {
    if worker_cfg.offline_fixture && worker_cfg.pilot_capable {
        anyhow::bail!("pilot_capable cannot be combined with offline_fixture");
    }
    std::fs::create_dir_all(&worker_cfg.root)?;
    let treasury_store = match worker_cfg.treasury_root.as_ref() {
        Some(r) => TreasuryStore::new(r.clone()),
        None => TreasuryStore::default_store_for(worker_cfg.network)?,
    };

    let mut cfg = AppConfig::load_research("config/strategies.toml", None)
        .or_else(|_| AppConfig::from_embedded_defaults(&worker_cfg.root))?;
    cfg.poll_interval_ms = worker_cfg.poll_interval_ms.clamp(200, 30_000);
    cfg.data_dir = worker_cfg.root.clone();
    cfg.db_path = worker_cfg.db_path.clone();

    let venues: Vec<Box<dyn VenueAdapter>> = if worker_cfg.offline_fixture {
        cfg.live_trading = false;
        vec![Box::new(OfflineObservationVenue)]
    } else if worker_cfg.pilot_capable {
        let profile = treasury_store.load_profile()?.ok_or_else(|| {
            anyhow!(
                "{} Treasury wallet profile required for pilot-capable worker",
                worker_cfg.network.label()
            )
        })?;
        let auth_req = LiveAuthorizationRequest::from_treasury_store_at(
            &treasury_store,
            ExecutionChannel::ProductionEngine,
            true,
            true,
        );
        crate::live_gate::require_live_runtime_construction_at(&treasury_store, &auth_req)?;
        cfg.live_trading = true;
        cfg.hl_account_address = Some(profile.dedicated_wallet_address);
        if worker_cfg.network.is_testnet() {
            let mainnet_peer = TreasuryStore::default_store().ok();
            let v = crate::adapters::hyperliquid::HyperliquidAdapter::new_testnet_from_store(
                &cfg,
                &treasury_store,
                mainnet_peer.as_ref(),
            )
            .await?;
            vec![Box::new(v)]
        } else {
            vec![crate::adapters::make_venue(VenueKind::Hyperliquid, &cfg).await?]
        }
    } else {
        cfg.live_trading = false;
        if worker_cfg.network.is_testnet() {
            let v = crate::adapters::hyperliquid::HyperliquidAdapter::new_testnet(&cfg).await?;
            vec![Box::new(v)]
        } else {
            vec![crate::adapters::make_venue(VenueKind::Hyperliquid, &cfg).await?]
        }
    };

    run_headless_engine_worker_with_venues(worker_cfg, cfg, venues, stop).await
}

/// Runs the authoritative headless engine worker over explicitly provided venues.
/// Production binaries call `run_headless_engine_worker`; integration suites supply
/// production-shaped controlled venues here without introducing any release test bypass.
pub async fn run_headless_engine_worker_with_venues(
    worker_cfg: EngineWorkerConfig,
    mut cfg: AppConfig,
    venues: Vec<Box<dyn VenueAdapter>>,
    stop: Arc<AtomicBool>,
) -> Result<u64> {
    if worker_cfg.offline_fixture && worker_cfg.pilot_capable {
        anyhow::bail!("pilot_capable cannot be combined with offline_fixture");
    }
    std::fs::create_dir_all(&worker_cfg.root)?;
    let storage = Storage::open(&worker_cfg.db_path)?;
    storage.migrate()?;

    let u_cfg = match worker_cfg.strategy_config.as_ref() {
        Some(p) => Some(UnifiedStrategyConfig::load_artifact(p)?),
        None => None,
    };

    let authority =
        EngineControlAuthority::new(&worker_cfg.engine_id, stop.clone(), Some(storage.clone()));
    authority.set_network(worker_cfg.network.slug());
    {
        let mut st = authority.state.lock().unwrap();
        if !st.emergency_suspended {
            st.mode = "OBSERVATION".into();
        }
    }
    authority.configure_supervisor(worker_cfg.supervisor_pid, Utc::now().timestamp_millis());
    if worker_cfg.pilot_capable {
        let sup_alive = worker_cfg
            .supervisor_pid
            .is_some_and(|p| p > 0 && crate::watchdog::is_process_alive(p));
        let sup_issue = (!sup_alive)
            .then(|| "external WatchdogSupervisor required for pilot-capable worker".to_string());
        authority
            .pilot
            .set_supervisor_status(true, sup_alive, sup_issue);
        authority
            .pilot
            .set_expected_grant_scope(Some(if worker_cfg.network.is_testnet() {
                PilotGrantScope::TestnetSandbox
            } else {
                PilotGrantScope::ProductionMainnet
            }));
    }
    authority.persist_state();

    let treasury_store = match worker_cfg.treasury_root.as_ref() {
        Some(r) => TreasuryStore::new(r.clone()),
        None => TreasuryStore::default_store_for(worker_cfg.network)?,
    };
    let effective_treasury_root = treasury_store.root().to_path_buf();
    let trust_store = match worker_cfg.trust_store_root.as_ref() {
        Some(r) => TrustStore::at_root(r.clone()),
        None => TrustStore::open_default()?,
    };

    let (account_scope, adapter_signer_scope) = if worker_cfg.pilot_capable {
        let (acct, signer) = venues
            .first()
            .and_then(|v| v.account_identity())
            .ok_or_else(|| {
                anyhow!(
                    "pilot-capable venue adapter missing authenticated (account, signer) identity"
                )
            })?;
        authority.set_account_masked(mask_address(&acct));
        cfg.hl_account_address = Some(acct.clone());
        (acct, signer)
    } else {
        (
            crate::ownership::configured_account(&cfg)?.unwrap_or_else(|| "local-engine".into()),
            String::new(),
        )
    };
    let settlement_store = SettlementStore::open(storage.clone(), &account_scope)?;

    let account_stream = if worker_cfg.pilot_capable && !worker_cfg.offline_fixture {
        venues.iter().find_map(|v| {
            let (acct, _) = v.account_identity()?;
            let ws_url = v.account_stream_ws_url()?;
            crate::account_stream::spawn_account_stream(
                crate::account_stream::AccountStreamConfig {
                    ws_url,
                    account: acct,
                },
            )
            .ok()
        })
    } else {
        None
    };

    let symbols = if worker_cfg.symbols.is_empty() {
        vec!["BTC".to_string(), "ETH".to_string()]
    } else {
        worker_cfg.symbols.clone()
    };
    let research_symbols = symbols.clone();

    let mut engine = Engine::new_with_venues_scoped(
        cfg,
        storage,
        venues,
        symbols,
        worker_cfg.pilot_capable,
        None,
        Some(authority.clone()),
        None,
        u_cfg,
        Some(settlement_store),
        BTreeMap::new(),
        false,
        worker_cfg
            .treasury_root
            .as_deref()
            .or(Some(effective_treasury_root.as_path())),
    )
    .await?;
    engine.set_supervisor_heartbeat_timeout_ms(worker_cfg.supervisor_heartbeat_timeout_ms);
    if let Some(stream) = account_stream {
        engine.set_account_stream(stream);
    }
    let loaded_strategy_sha3 = engine.unified_strategy_config().config_sha3()?;
    let loaded_risk_sha3 = engine.sovereign_risk_policy().policy_sha3()?;
    authority.set_deployed_digests(loaded_strategy_sha3.clone(), loaded_risk_sha3.clone());

    if worker_cfg.pilot_capable {
        let check_preconditions = |auth_for_cb: &EngineControlAuthority,
                                   treas_cb: &TreasuryStore,
                                   expected_strat_sha3: &str,
                                   expected_risk_sha3: &str,
                                   strat_sha_cb: &str,
                                   risk_sha_cb: &str|
         -> Result<(
            Option<crate::treasury::TreasuryProfile>,
            bool,
            bool,
        )> {
            ensure!(
                expected_strat_sha3.trim() == strat_sha_cb,
                "strategy config digest mismatch (worker loaded '{}', request sent '{}')",
                strat_sha_cb,
                expected_strat_sha3
            );
            ensure!(
                expected_risk_sha3.trim() == risk_sha_cb,
                "risk policy digest mismatch (worker loaded '{}', request sent '{}')",
                risk_sha_cb,
                expected_risk_sha3
            );
            let snap = auth_for_cb.snapshot();
            ensure!(
                !snap.emergency_suspended,
                "cannot activate session during emergency suspension"
            );
            ensure!(
                !snap.breaker_latched,
                "cannot activate session while AEGIS breaker is latched"
            );
            ensure!(
                snap.unresolved_intents == 0,
                "cannot activate session with {} unresolved intents",
                snap.unresolved_intents
            );
            ensure!(
                snap.engine_ticks > 0 && snap.recovery_status == "clean",
                "cannot activate until engine recovery and settlement checks are clean (status: {})",
                snap.recovery_status
            );
            ensure!(
                activation_tick_is_fresh(snap.last_tick_ms, Utc::now().timestamp_millis()),
                "cannot activate until the worker reports a fresh completed engine tick"
            );
            ensure!(
                snap.protective_stops_verified,
                "cannot activate session without verified protective stops"
            );
            let spid = snap.supervisor_pid.ok_or_else(|| {
                anyhow!("cannot activate session without active external WatchdogSupervisor (--supervisor-pid)")
            })?;
            ensure!(
                snap.supervisor_alive && crate::watchdog::is_process_alive(spid),
                "cannot activate session: watchdog supervisor pid={spid} is not alive"
            );
            let profile = treas_cb.load_profile().context("load Treasury profile")?;
            let key_present = treas_cb.has_protected_key();
            Ok((profile, key_present, snap.emergency_suspended))
        };

        let adapter_account = account_scope.clone();
        let adapter_signer = adapter_signer_scope;
        let auth_for_cb = authority.clone();
        let tstore_cb = trust_store.clone();
        let treas_cb = treasury_store.clone();
        let strat_sha_cb = loaded_strategy_sha3;
        let risk_sha_cb = loaded_risk_sha3;
        let enabled_ids: Vec<_> = engine
            .unified_strategy_config()
            .pilot_strategy_ids()
            .collect();
        if worker_cfg.network.is_testnet() {
            authority.set_testnet_activator(Arc::new(
                move |limits, consent, expected_strat_sha3, expected_risk_sha3, now_ms| {
                    ensure!(
                        enabled_ids.contains(&limits.qualified_strategy_id.as_str()),
                        "The approved strategy is not enabled in the worker configuration"
                    );
                    let (profile, key_present, suspended) = check_preconditions(
                        &auth_for_cb,
                        &treas_cb,
                        expected_strat_sha3,
                        expected_risk_sha3,
                        &strat_sha_cb,
                        &risk_sha_cb,
                    )?;
                    authorize_autonomous_testnet_session(TestnetSessionRequest {
                        strategy_config_sha3: &strat_sha_cb,
                        risk_policy_sha3: &risk_sha_cb,
                        limits: limits.clone(),
                        owner_consent_statement: consent,
                        adapter_account: &adapter_account,
                        engine_signer: &adapter_signer,
                        treasury_profile: profile.as_ref(),
                        treasury_key_present: key_present,
                        emergency_suspended: suspended,
                        now_ms,
                    })
                },
            ));
        } else {
            authority.set_pilot_activator(Arc::new(
                move |limits, consent, expected_strat_sha3, expected_risk_sha3, now_ms| {
                    ensure!(
                        enabled_ids.contains(&limits.qualified_strategy_id.as_str()),
                        "The approved strategy is not enabled in the worker configuration"
                    );
                    let (profile, key_present, suspended) = check_preconditions(
                        &auth_for_cb,
                        &treas_cb,
                        expected_strat_sha3,
                        expected_risk_sha3,
                        &strat_sha_cb,
                        &risk_sha_cb,
                    )?;
                    authorize_restricted_mainnet_pilot(MainnetPilotRequest {
                        trust_store: &tstore_cb,
                        strategy_config_sha3: &strat_sha_cb,
                        risk_policy_sha3: &risk_sha_cb,
                        limits: limits.clone(),
                        owner_consent_statement: consent,
                        adapter_account: &adapter_account,
                        engine_signer: &adapter_signer,
                        treasury_profile: profile.as_ref(),
                        treasury_key_present: key_present,
                        emergency_suspended: suspended,
                        now_ms,
                    })
                },
            ));
        }
    }

    let mut ipc_server =
        EngineIpcServer::start_with_authority(&worker_cfg.root, authority.clone())?;

    let poll_ms = worker_cfg.poll_interval_ms.clamp(200, 30_000);
    let mut tick: u64 = 0;
    let mut research_schedule = ShadowResearchSchedule::default();
    let research_cancel = Arc::new(AtomicBool::new(false));
    let mut research_job: Option<std::thread::JoinHandle<()>> = None;
    let mut last_qualification_check = None;
    loop {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if worker_cfg.pilot_capable && worker_cfg.network.is_mainnet() {
            if let Some(grant) = authority.pilot.snapshot() {
                let now = tokio::time::Instant::now();
                let due = last_qualification_check.as_ref().is_none_or(
                    |(session, checked_at): &(String, tokio::time::Instant)| {
                        session != grant.session_id()
                            || now.duration_since(*checked_at) >= Duration::from_secs(2)
                    },
                );
                if due {
                    last_qualification_check = Some((grant.session_id().to_owned(), now));
                    let hold = match trust_store.revoked_ids() {
                        Ok(revoked)
                            if grant
                                .qualification_record_ids()
                                .iter()
                                .any(|id| revoked.contains(id)) =>
                        {
                            Some("Qualification evidence for this session was revoked.")
                        }
                        Err(_) => Some("The worker could not check qualification revocations."),
                        _ => None,
                    };
                    if let Some(reason) = hold {
                        if authority.pilot.revoke_session(grant.session_id(), reason) {
                            authority.record_decision(crate::engine_ipc::DecisionExplanation {
                                timestamp_ms: Utc::now().timestamp_millis(),
                                symbol: String::new(),
                                strategy: grant.limits().qualified_strategy_id.clone(),
                                outcome: "Session revoked".into(),
                                reason: reason.into(),
                            });
                        }
                    }
                }
            }
        }
        tick = tick.saturating_add(1);
        let _ = engine.step_once(tick).await;
        if stop.load(Ordering::SeqCst) {
            break;
        }
        if let Some(max_t) = worker_cfg.max_ticks {
            if tick >= max_t {
                break;
            }
        }
        if worker_cfg.pilot_capable {
            let status = authority.snapshot();
            let active_grant = authority.pilot.snapshot().filter(|grant| {
                grant.is_active_at(Utc::now().timestamp_millis())
                    && status.supervisor_alive
                    && !status.emergency_suspended
            });
            if research_job.as_ref().is_some_and(|job| job.is_finished()) {
                if let Some(job) = research_job.take() {
                    let _ = job.join();
                }
            }
            let slow_tick = status.tick_latency_ms >= poll_ms;
            let action = research_schedule.poll(
                tokio::time::Instant::now(),
                active_grant.as_ref().map(|grant| grant.session_id()),
                slow_tick,
                research_job.is_some(),
            );
            if action == ShadowResearchAction::Cancel {
                let already_cancelled = research_cancel.swap(true, Ordering::Relaxed);
                if !already_cancelled
                    && slow_tick
                    && active_grant.is_some()
                    && research_job.is_some()
                {
                    authority.record_decision(crate::engine_ipc::DecisionExplanation {
                        timestamp_ms: Utc::now().timestamp_millis(),
                        symbol: String::new(),
                        strategy: "Shadow research".into(),
                        outcome: "Research paused".into(),
                        reason: "An engine tick used its full time budget. Hydra paused research to prioritize position management.".into(),
                    });
                }
            }
            if let Some(grant) = active_grant.filter(|_| action == ShadowResearchAction::Start) {
                let session = grant.session_id().to_owned();
                research_cancel.store(false, Ordering::Relaxed);
                let cancel = research_cancel.clone();
                let network = worker_cfg.network;
                let symbols =
                    approved_shadow_markets(&research_symbols, &grant.limits().allowed_instruments);
                if !symbols.is_empty() {
                    authority.record_decision(crate::engine_ipc::DecisionExplanation {
                        timestamp_ms: Utc::now().timestamp_millis(),
                        symbol: String::new(),
                        strategy: "Shadow research".into(),
                        outcome: "Research starting".into(),
                        reason: format!(
                            "Hydra is starting a shadow evaluation of {} approved markets.",
                            symbols.len()
                        ),
                    });
                }
                let path = worker_cfg.root.join("shadow-research");
                let research_authority = authority.clone();
                match std::thread::Builder::new()
                    .name("hydra-worker-shadow-research".into())
                    .spawn(move || {
                        let result = if symbols.is_empty() {
                            Err(anyhow::anyhow!(
                                "No configured research market matches the active grant."
                            ))
                        } else {
                            crate::autonomy::run_autonomous_research_cycle(
                                network, &symbols, &path, None, &cancel, None,
                            )
                        };
                        let completed_at = Utc::now().timestamp_millis();
                        let worker_state = research_authority.snapshot();
                        if cancel.load(Ordering::Relaxed)
                            || !worker_state.supervisor_alive
                            || worker_state.emergency_suspended
                            || !research_authority.pilot.snapshot().is_some_and(|current| {
                                current.session_id() == session
                                    && current.is_active_at(completed_at)
                            })
                        {
                            return;
                        }
                        let reason = match result {
                            Ok(outcome) => {
                                format!("Candidate evaluated in shadow. {}", outcome.explanation)
                            }
                            Err(error) => {
                                crate::telemetry::redact_diagnostic(&format!("{error:#}"))
                            }
                        };
                        research_authority.record_decision(
                            crate::engine_ipc::DecisionExplanation {
                                timestamp_ms: completed_at,
                                symbol: String::new(),
                                strategy: "Shadow research".into(),
                                outcome: "Research cycle ended".into(),
                                reason,
                            },
                        );
                    }) {
                    Ok(job) => research_job = Some(job),
                    Err(error) => {
                        authority.record_decision(crate::engine_ipc::DecisionExplanation {
                            timestamp_ms: Utc::now().timestamp_millis(),
                            symbol: String::new(),
                            strategy: "Shadow research".into(),
                            outcome: "Research could not start".into(),
                            reason: crate::telemetry::redact_diagnostic(&error.to_string()),
                        })
                    }
                }
            }
        }
        let waited_step = Duration::from_millis(50);
        let target = Duration::from_millis(poll_ms);
        let mut elapsed = Duration::ZERO;
        while elapsed < target && !stop.load(Ordering::SeqCst) {
            sleep(waited_step).await;
            elapsed += waited_step;
        }
    }
    research_cancel.store(true, Ordering::Relaxed);
    ipc_server.stop();
    let _ = Decimal::ZERO;
    Ok(tick)
}
