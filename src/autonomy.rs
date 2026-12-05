//! Sovereign Autonomous Coordination: Background Task Lifecycle, Host Resource Monitoring &
//! Automatic Performance Throttling, Multi-Family Strategy Research, and Auto Testnet Proof.
//!
//! Safety & truthfulness invariants:
//! - `TaskRegistry::stop_nonessential_tasks()` cancels research/discovery/UI tasks cleanly
//!   without ever interrupting essential `EngineWorker` / `EngineSupervisor` protective loops.
//! - Research NEVER manufactures profitability: if historical OOS gates fail, Mainnet returns
//!   `NO_QUALIFIED_STRATEGY` (`qualified_for_mainnet = false`) while saving reproducible artifacts
//!   and allowing isolated Testnet autonomous execution with conservative stops.

use crate::config::AppConfig;
use crate::core::Candle;
use crate::fang_engine::{StrategyFamily, UnifiedStrategyConfig};
use crate::genesis_nsga2::{run_nsga2_campaign_with_cancel, Nsga2Options};
use crate::oracle_research::{ExecutionModelConfig, InstrumentSpec, MultiMarketDataset};
use crate::qualification::{evaluate_historical_oos_with_execution, StrategyAcceptanceVerdict};
use crate::testnet_qualify::{run_testnet_scenario, TestnetQualifyReport, TestnetScenarioParams};
use crate::treasury::{TradingNetwork, TreasuryStore};
use crate::trusted_evidence::TrustStore;
use anyhow::{anyhow, ensure, Context, Result};
use chrono::{TimeZone, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    EngineSupervisor,
    EngineWorker,
    AutonomousResearch,
    MarketDiscovery,
    TestnetQualification,
    PublicPaperQualification,
}

impl TaskKind {
    pub const fn is_essential(self) -> bool {
        matches!(self, Self::EngineSupervisor | Self::EngineWorker)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::EngineSupervisor => "Watchdog Supervisor",
            Self::EngineWorker => "Trading Engine Worker",
            Self::AutonomousResearch => "Autonomous Strategy Research",
            Self::MarketDiscovery => "Wallet & Market Discovery",
            Self::TestnetQualification => "Testnet Functional Proof",
            Self::PublicPaperQualification => "Public Paper Lifecycle",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskStatus {
    Running,
    Cancelling,
    Completed,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskRecord {
    pub id: String,
    pub kind: TaskKind,
    pub essential: bool,
    pub status: TaskStatus,
    pub progress_pct: u8,
    pub started_at_ms: i64,
    pub updated_at_ms: i64,
    pub detail: String,
}

#[derive(Debug, Clone)]
pub struct TaskCancelHandle {
    pub id: String,
    pub essential: bool,
    pub cancel_flag: Arc<AtomicBool>,
    pub registry: TaskRegistry,
}

impl TaskCancelHandle {
    pub fn is_cancelled(&self) -> bool {
        self.cancel_flag.load(Ordering::SeqCst)
    }

    pub fn update(&self, progress_pct: u8, detail: impl Into<String>) {
        self.registry.update(&self.id, progress_pct, detail);
    }

    pub fn finish(&self, ok: bool, detail: impl Into<String>) {
        let st = if self.is_cancelled() && !self.essential {
            TaskStatus::Cancelled
        } else if ok {
            TaskStatus::Completed
        } else {
            TaskStatus::Failed
        };
        self.registry.complete(&self.id, st, detail);
    }
}

#[derive(Debug, Clone, Default)]
pub struct TaskRegistry {
    tasks: Arc<Mutex<BTreeMap<String, (TaskRecord, Arc<AtomicBool>)>>>,
}

impl TaskRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register(
        &self,
        id: impl Into<String>,
        kind: TaskKind,
        detail: impl Into<String>,
    ) -> TaskCancelHandle {
        let id = id.into();
        let now_ms = Utc::now().timestamp_millis();
        let flag = Arc::new(AtomicBool::new(false));
        let rec = TaskRecord {
            id: id.clone(),
            kind,
            essential: kind.is_essential(),
            status: TaskStatus::Running,
            progress_pct: 0,
            started_at_ms: now_ms,
            updated_at_ms: now_ms,
            detail: detail.into(),
        };
        self.tasks
            .lock()
            .unwrap()
            .insert(id.clone(), (rec, flag.clone()));
        TaskCancelHandle {
            id,
            essential: kind.is_essential(),
            cancel_flag: flag,
            registry: self.clone(),
        }
    }

    pub fn upsert_external(
        &self,
        id: impl Into<String>,
        kind: TaskKind,
        status: TaskStatus,
        progress_pct: u8,
        detail: impl Into<String>,
    ) {
        let id = id.into();
        let now_ms = Utc::now().timestamp_millis();
        let mut g = self.tasks.lock().unwrap();
        let started_at_ms = g.get(&id).map_or(now_ms, |(r, _)| r.started_at_ms);
        let flag = g
            .get(&id)
            .map(|(_, f)| f.clone())
            .unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        g.insert(
            id.clone(),
            (
                TaskRecord {
                    id,
                    kind,
                    essential: kind.is_essential(),
                    status,
                    progress_pct: progress_pct.min(100),
                    started_at_ms,
                    updated_at_ms: now_ms,
                    detail: detail.into(),
                },
                flag,
            ),
        );
    }

    pub fn update(&self, id: &str, progress_pct: u8, detail: impl Into<String>) {
        if let Some((rec, _)) = self.tasks.lock().unwrap().get_mut(id) {
            rec.progress_pct = progress_pct.min(100);
            rec.updated_at_ms = Utc::now().timestamp_millis();
            rec.detail = detail.into();
        }
    }

    pub fn complete(&self, id: &str, status: TaskStatus, detail: impl Into<String>) {
        if let Some((rec, _)) = self.tasks.lock().unwrap().get_mut(id) {
            rec.status = status;
            if status == TaskStatus::Completed {
                rec.progress_pct = 100;
            }
            rec.updated_at_ms = Utc::now().timestamp_millis();
            rec.detail = detail.into();
        }
    }

    /// Cancels all non-essential background tasks (research, discovery, qualification) while
    /// keeping essential engine and watchdog supervision tasks completely untouched.
    pub fn stop_nonessential_tasks(&self) -> usize {
        let mut stopped = 0usize;
        let now_ms = Utc::now().timestamp_millis();
        let mut g = self.tasks.lock().unwrap();
        for (_id, (rec, flag)) in g.iter_mut() {
            if !rec.essential && matches!(rec.status, TaskStatus::Running) {
                flag.store(true, Ordering::SeqCst);
                rec.status = TaskStatus::Cancelling;
                rec.updated_at_ms = now_ms;
                rec.detail = "Stopped by owner non-essential task control".into();
                stopped += 1;
            }
        }
        stopped
    }

    pub fn snapshot(&self) -> Vec<TaskRecord> {
        self.tasks
            .lock()
            .unwrap()
            .values()
            .map(|(r, _)| r.clone())
            .collect()
    }

    pub fn active_nonessential_count(&self) -> usize {
        self.tasks
            .lock()
            .unwrap()
            .values()
            .filter(|(r, _)| {
                !r.essential && matches!(r.status, TaskStatus::Running | TaskStatus::Cancelling)
            })
            .count()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ThrottleState {
    pub active: bool,
    pub recommended_frame_cap: u32,
    pub pause_background_research: bool,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResourceSnapshot {
    pub timestamp_ms: i64,
    pub logical_cores: usize,
    pub ram_total_mb: Option<u64>,
    pub ram_available_mb: Option<u64>,
    pub ram_used_pct: Option<f64>,
    pub available_disk_mb: Option<u64>,
    pub db_size_kb: u64,
    pub ui_frame_ms: f64,
    pub engine_tick_ms: u64,
    pub gpu_utilization_pct: Option<u32>,
    pub gpu_name: Option<String>,
    pub throttle: ThrottleState,
}

#[derive(Debug, Clone)]
pub struct ResourceMonitor {
    base_frame_cap: u32,
    frame_ema_ms: f64,
    last_sample_at: Option<Instant>,
    cached_host: Option<crate::watchdog::HostResourceSnapshot>,
}

impl ResourceMonitor {
    pub fn new(base_frame_cap: u32) -> Self {
        Self {
            base_frame_cap: base_frame_cap.clamp(15, 144),
            frame_ema_ms: 16.0,
            last_sample_at: None,
            cached_host: None,
        }
    }

    /// Evaluates host RAM/disk/GPU telemetry together with UI frame latency and engine tick
    /// latency, activating automatic performance throttling before background load degrades UX.
    pub fn sample(
        &mut self,
        root: &Path,
        db_path: &Path,
        ui_frame_ms: f64,
        engine_tick_ms: u64,
    ) -> ResourceSnapshot {
        let refresh_host = self
            .last_sample_at
            .is_none_or(|t| t.elapsed() >= Duration::from_secs(3));
        if refresh_host {
            self.cached_host = Some(crate::watchdog::measure_host_resources(root, db_path));
            self.last_sample_at = Some(Instant::now());
        }
        let cached = self.cached_host.clone();
        self.sample_with_host(cached.as_ref(), ui_frame_ms, engine_tick_ms)
    }

    /// Evaluates frame cadence, engine tick latency, and optional background-sampled host
    /// telemetry without performing synchronous subprocess, disk, or kernel queries on the UI thread.
    pub fn sample_with_host(
        &mut self,
        host: Option<&crate::watchdog::HostResourceSnapshot>,
        ui_frame_ms: f64,
        engine_tick_ms: u64,
    ) -> ResourceSnapshot {
        let clamped_frame = if ui_frame_ms.is_finite() && ui_frame_ms > 0.0 {
            ui_frame_ms.clamp(1.0, 2_000.0)
        } else {
            16.0
        };
        self.frame_ema_ms = self.frame_ema_ms * 0.8 + clamped_frame * 0.2;

        let fallback;
        let resolved = match host {
            Some(h) => h,
            None => {
                fallback = crate::watchdog::HostResourceSnapshot {
                    timestamp_ms: Utc::now().timestamp_millis(),
                    logical_cores: std::thread::available_parallelism()
                        .map(|n| n.get())
                        .unwrap_or(1),
                    ram_total_mb: None,
                    ram_available_mb: None,
                    available_disk_bytes: None,
                    db_bytes: 0,
                    gpu_name: None,
                    vram_used_mb: None,
                    vram_total_mb: None,
                    gpu_utilization_pct: None,
                };
                &fallback
            }
        };
        let ram_used_pct = match (resolved.ram_total_mb, resolved.ram_available_mb) {
            (Some(tot), Some(avail)) if tot > 0 => {
                Some(((tot.saturating_sub(avail)) as f64 / tot as f64) * 100.0)
            }
            _ => None,
        };
        let throttle = Self::compute_throttle(
            self.base_frame_cap,
            self.frame_ema_ms,
            engine_tick_ms,
            resolved.ram_available_mb,
            ram_used_pct,
        );
        ResourceSnapshot {
            timestamp_ms: resolved.timestamp_ms,
            logical_cores: resolved.logical_cores,
            ram_total_mb: resolved.ram_total_mb,
            ram_available_mb: resolved.ram_available_mb,
            ram_used_pct,
            available_disk_mb: resolved.available_disk_bytes.map(|b| b / (1024 * 1024)),
            db_size_kb: resolved.db_bytes / 1024,
            ui_frame_ms: self.frame_ema_ms,
            engine_tick_ms,
            gpu_utilization_pct: resolved.gpu_utilization_pct,
            gpu_name: resolved.gpu_name.clone(),
            throttle,
        }
    }

    pub fn compute_throttle(
        base_frame_cap: u32,
        frame_ema_ms: f64,
        engine_tick_ms: u64,
        ram_available_mb: Option<u64>,
        ram_used_pct: Option<f64>,
    ) -> ThrottleState {
        let mut reasons = Vec::new();
        let mut cap = base_frame_cap.clamp(15, 144);
        let mut pause_research = false;

        if frame_ema_ms > 42.0 {
            reasons.push(format!("UI frame avg {frame_ema_ms:.1} ms > 42 ms"));
            cap = cap.min(30);
            pause_research = true;
        }
        if engine_tick_ms > 750 {
            reasons.push(format!("Engine tick {engine_tick_ms} ms > 750 ms"));
            cap = cap.min(30);
            pause_research = true;
        }
        if let Some(avail) = ram_available_mb {
            if avail < 768 {
                reasons.push(format!("Low free RAM ({avail} MB < 768 MB)"));
                cap = cap.min(24);
                pause_research = true;
            }
        }
        if let Some(pct) = ram_used_pct {
            if pct > 92.0 {
                reasons.push(format!("High host RAM utilization ({pct:.0}% > 92%)"));
                cap = cap.min(30);
                pause_research = true;
            }
        }
        ThrottleState {
            active: !reasons.is_empty(),
            recommended_frame_cap: cap,
            pause_background_research: pause_research,
            reason: if reasons.is_empty() {
                "Nominal headroom".into()
            } else {
                reasons.join("; ")
            },
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutonomousResearchOutcome {
    pub network: TradingNetwork,
    pub qualified_for_mainnet: bool,
    pub verdict_label: String,
    pub recommended_strategy_id: String,
    pub recommended_config_sha3: String,
    pub strategy_artifact_path: PathBuf,
    pub evaluated_bars: usize,
    pub holdout_return_pct: f64,
    pub wf_mean_oos_pct: f64,
    pub max_drawdown_pct: f64,
    pub profit_factor: Option<f64>,
    pub trades_count: usize,
    pub explanation: String,
    pub blocking_reasons: Vec<String>,
}

/// Finds a locally saved Mainnet configuration with still-valid evidence for
/// this executable. Recovery never trusts the filename as the configuration digest.
#[cfg(any(feature = "desktop", test))]
pub(crate) fn find_qualified_mainnet_strategy(
    output_dir: &Path,
    trust: &TrustStore,
    cancel: &AtomicBool,
) -> Option<(PathBuf, String)> {
    use crate::trusted_evidence::{DeploymentBinding, TrustedEvidenceKind};

    let mut candidates: Vec<_> = std::fs::read_dir(output_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name();
            let name = name.to_str()?;
            if !(name == "autonomous_strategy_mainnet.json"
                || (name.starts_with("autonomous_strategy_mainnet_") && name.ends_with(".json")))
                || !entry.file_type().ok()?.is_file()
            {
                return None;
            }
            Some((entry.metadata().ok()?.modified().ok()?, entry.path()))
        })
        .collect();
    candidates.sort_unstable();
    let now_ms = Utc::now().timestamp_millis();
    for (_, path) in candidates.into_iter().rev() {
        if cancel.load(Ordering::SeqCst) {
            break;
        }
        let Ok(config) = UnifiedStrategyConfig::load_artifact(&path) else {
            continue;
        };
        let Ok(digest) = config.config_sha3() else {
            continue;
        };
        let binding = DeploymentBinding::current(&digest);
        if trust
            .latest_valid(
                TrustedEvidenceKind::HistoricalOosQualification,
                &binding,
                now_ms,
            )
            .satisfied
        {
            return Some((path, digest));
        }
    }
    None
}

/// Fetch completed public historical candles and funding rates from `network.info_url()`.
pub fn fetch_public_market_dataset(
    network: TradingNetwork,
    symbols: &[String],
    interval: &str,
    bars_per_symbol: usize,
    cancel: &AtomicBool,
) -> Result<MultiMarketDataset> {
    let syms: Vec<String> = if symbols.is_empty() {
        vec!["BTC".into(), "ETH".into(), "SOL".into()]
    } else {
        symbols
            .iter()
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect()
    };
    let bar_ms: i64 = match interval {
        "15m" => 15 * 60_000,
        "1h" => 3_600_000,
        "4h" => 4 * 3_600_000,
        _ => 3_600_000,
    };
    let want_bars = bars_per_symbol.clamp(120, 4_500);
    let now_ms = Utc::now().timestamp_millis();
    let start_ms = now_ms - (want_bars as i64) * bar_ms;
    let info_url = network.info_url().to_string();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    rt.block_on(async move {
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(15))
            .redirect(reqwest::redirect::Policy::none())
            .build()?;

        #[derive(Deserialize)]
        struct WireCandle {
            t: i64,
            o: String,
            h: String,
            l: String,
            c: String,
            v: String,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct WireFunding {
            time: i64,
            funding_rate: String,
        }

        let mut bars_by_symbol = BTreeMap::new();
        let mut specs = BTreeMap::new();
        let mut funding_bps_1h = BTreeMap::new();

        for sym in &syms {
            ensure!(
                !cancel.load(Ordering::SeqCst),
                "research cancelled by owner"
            );
            let resp = client
                .post(&info_url)
                .json(&serde_json::json!({
                    "type": "candleSnapshot",
                    "req": {
                        "coin": sym,
                        "interval": interval,
                        "startTime": start_ms,
                        "endTime": now_ms,
                    }
                }))
                .send()
                .await
                .with_context(|| format!("fetch public candles for {sym}"))?;
            ensure!(
                resp.status().is_success(),
                "candleSnapshot HTTP {}",
                resp.status()
            );
            let raw: Vec<WireCandle> = resp.json().await?;
            let mut candles = Vec::new();
            for wc in raw {
                let (Ok(o), Ok(h), Ok(l), Ok(c), Ok(v)) = (
                    wc.o.parse::<f64>(),
                    wc.h.parse::<f64>(),
                    wc.l.parse::<f64>(),
                    wc.c.parse::<f64>(),
                    wc.v.parse::<f64>(),
                ) else {
                    continue;
                };
                if [o, h, l, c].iter().all(|x| x.is_finite() && *x > 0.0)
                    && v.is_finite()
                    && v >= 0.0
                {
                    if let Some(ts) = Utc.timestamp_millis_opt(wc.t).single() {
                        candles.push(Candle {
                            ts,
                            open: o,
                            high: h.max(o.max(c)),
                            low: l.min(o.min(c)),
                            close: c,
                            volume: v,
                        });
                    }
                }
            }
            candles.sort_by_key(|c| c.ts);
            candles.dedup_by_key(|c| c.ts);
            if candles.len() >= 100 {
                bars_by_symbol.insert(sym.clone(), candles);
                specs.insert(
                    sym.clone(),
                    InstrumentSpec {
                        symbol: sym.clone(),
                        max_leverage: 10.0,
                        maintenance_margin_rate: 0.05,
                        min_notional_usd: 10.0,
                    },
                );
            }

            if let Ok(fr) = client
                .post(&info_url)
                .json(&serde_json::json!({
                    "type": "fundingHistory",
                    "coin": sym,
                    "startTime": start_ms,
                }))
                .send()
                .await
            {
                if fr.status().is_success() {
                    if let Ok(items) = fr.json::<Vec<WireFunding>>().await {
                        let mut fmap = BTreeMap::new();
                        for it in items {
                            if let Ok(rate) = it.funding_rate.parse::<f64>() {
                                if rate.is_finite() {
                                    fmap.insert(it.time, rate * 10_000.0);
                                }
                            }
                        }
                        if !fmap.is_empty() {
                            funding_bps_1h.insert(sym.clone(), fmap);
                        }
                    }
                }
            }
        }

        ensure!(
            !bars_by_symbol.is_empty(),
            "no public market series had >= 100 completed candles on {}",
            network.label()
        );
        // Align on overlapping timeline for synchronized ORACLE evaluation.
        let mut common: Option<BTreeSet<i64>> = None;
        for bars in bars_by_symbol.values() {
            let set: BTreeSet<i64> = bars.iter().map(|c| c.ts.timestamp_millis()).collect();
            common = Some(match common {
                None => set,
                Some(acc) => acc.intersection(&set).copied().collect(),
            });
        }
        let common = common.unwrap_or_default();
        ensure!(
            common.len() >= 100,
            "common synchronized bar count {} < 100 minimum",
            common.len()
        );
        for bars in bars_by_symbol.values_mut() {
            bars.retain(|c| common.contains(&c.ts.timestamp_millis()));
        }
        Ok(MultiMarketDataset {
            bars_by_symbol,
            specs,
            funding_bps_1h,
            outage_windows: Vec::new(),
        })
    })
}

/// Evaluates multi-family FANG configs + bounded NSGA-II over `ds`, records historical OOS verdict
/// into `trust_store` (if provided), and saves a reproducible strategy artifact into `output_dir`.
/// Never fabricates edge: Mainnet stays `qualified_for_mainnet=false` if scientific OOS fails.
pub fn evaluate_dataset_autonomously(
    ds: &MultiMarketDataset,
    network: TradingNetwork,
    output_dir: &Path,
    trust_store: Option<&TrustStore>,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
) -> Result<AutonomousResearchOutcome> {
    evaluate_dataset_with_execution(
        ds,
        network,
        output_dir,
        trust_store,
        cancel,
        task,
        ExecutionModelConfig::default(),
    )
}

fn evaluate_dataset_with_execution(
    ds: &MultiMarketDataset,
    network: TradingNetwork,
    output_dir: &Path,
    trust_store: Option<&TrustStore>,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
    exec: ExecutionModelConfig,
) -> Result<AutonomousResearchOutcome> {
    ensure!(!cancel.load(Ordering::SeqCst), "research cancelled");
    std::fs::create_dir_all(output_dir)?;
    let (ts, _) = ds.validate_and_fingerprint()?;
    ensure!(
        ts.len() >= 100,
        "dataset requires at least 100 synchronized bars (got {})",
        ts.len()
    );
    if let Some(t) = task {
        t.update(
            25,
            format!("Running multi-family & NSGA-II search on {} bars", ts.len()),
        );
    }

    let embargo_bars = (ts.len() / 50).clamp(4, 18);
    let train_bars = ((ts.len() * 62) / 100).max(50);
    ensure!(
        train_bars + embargo_bars + 24 < ts.len(),
        "dataset too short for dev + embargo + holdout split"
    );

    let nsga_opts = Nsga2Options {
        seed: 17,
        population: 8,
        generations: 3,
        max_workers: 2,
        min_trades_required: 2,
        max_drawdown_cap_pct: 25.0,
        exec,
    };
    let development = ds.slice_range(0, train_bars)?;
    // GENESIS has its own train/validation split inside the development data.
    // The outer holdout is untouched until one configuration has been picked.
    let nsga = run_nsga2_campaign_with_cancel(
        &development,
        train_bars * 3 / 5,
        embargo_bars,
        &nsga_opts,
        None,
        Some(cancel),
    )?;
    ensure!(!cancel.load(Ordering::SeqCst), "research cancelled");

    let mut candidates: Vec<(String, UnifiedStrategyConfig)> = vec![
        (
            "multi_family_balanced".into(),
            UnifiedStrategyConfig {
                enabled_families: vec![
                    StrategyFamily::AdaptiveEmaAnchor,
                    StrategyFamily::MomentumBreakout,
                    StrategyFamily::MeanReversion,
                    StrategyFamily::RsiDivergence,
                    StrategyFamily::TrendContinuation,
                    StrategyFamily::VolatilityBreakout,
                    StrategyFamily::FundingAwareCarry,
                ],
                fast_ema: 6,
                slow_ema: 18,
                ..Default::default()
            },
        ),
        (
            "trend_carry_conservative".into(),
            UnifiedStrategyConfig {
                enabled_families: vec![
                    StrategyFamily::AdaptiveEmaAnchor,
                    StrategyFamily::TrendContinuation,
                    StrategyFamily::FundingAwareCarry,
                ],
                fast_ema: 8,
                slow_ema: 24,
                min_expected_edge_bps: 10.0,
                ..Default::default()
            },
        ),
    ];
    if let Some(best_front) = nsga.pareto_front.first() {
        let mut cfg = best_front.params.to_unified_config();
        cfg.enabled_families = vec![
            StrategyFamily::AdaptiveEmaAnchor,
            StrategyFamily::MomentumBreakout,
            StrategyFamily::MeanReversion,
            StrategyFamily::FundingAwareCarry,
        ];
        candidates.push((best_front.id.clone(), cfg));
    }

    let mut selected: Option<(String, UnifiedStrategyConfig, f64)> = None;
    // A supervised grant permits one executable family. Score that exact
    // deployment shape rather than qualifying a blend the worker cannot run.
    for (cid, template) in candidates {
        let families = template.enabled_families.clone();
        for family in families {
            ensure!(!cancel.load(Ordering::SeqCst), "research cancelled");
            let mut ccfg = template.clone();
            ccfg.enabled_families = vec![family];
            let Some(strategy_id) = ccfg.pilot_strategy_ids().next() else {
                continue;
            };
            let development_report =
                crate::oracle_research::simulate_portfolio(&development, &ccfg, &nsga_opts.exec)?;
            let score = development_report.metrics.net_return_pct
                - development_report.metrics.max_drawdown_pct;
            if score.is_finite() && selected.as_ref().is_none_or(|(_, _, best)| score > *best) {
                selected = Some((format!("{cid}/{strategy_id}"), ccfg, score));
            }
        }
    }

    let (best_id, best_cfg, _) =
        selected.ok_or_else(|| anyhow!("no research candidates had a finite development score"))?;
    if let Some(t) = task {
        t.update(65, "Testing one frozen candidate on untouched holdout data");
    }
    ensure!(!cancel.load(Ordering::SeqCst), "research cancelled");
    let holdout_ds = ds.slice_range(train_bars + embargo_bars, ts.len())?;
    let (verdict, report_json) = evaluate_historical_oos_with_execution(
        &holdout_ds,
        &best_cfg,
        3,
        embargo_bars.min(8),
        trust_store,
        &nsga_opts.exec,
    )?;
    ensure!(!cancel.load(Ordering::SeqCst), "research cancelled");
    let config_sha3 = best_cfg.config_sha3()?;
    let artifact_path = output_dir.join(format!(
        "autonomous_strategy_{}_{config_sha3}.json",
        network.slug()
    ));
    crate::treasury::write_atomic_restricted(
        &artifact_path,
        &serde_json::to_vec_pretty(&best_cfg)?,
    )?;

    let holdout_return_pct = report_json["portfolio"]["metrics"]["net_return_pct"]
        .as_f64()
        .context("qualification report omitted holdout return")?;
    let wf_mean_oos_pct = report_json["walk_forward"]["mean_oos_return_pct"]
        .as_f64()
        .context("qualification report omitted walk-forward return")?;
    let max_drawdown_pct = report_json["portfolio"]["metrics"]["max_drawdown_pct"]
        .as_f64()
        .context("qualification report omitted maximum drawdown")?;
    let profit_factor = report_json["portfolio"]["metrics"]["profit_factor"].as_f64();
    let trades_count = report_json["portfolio"]["metrics"]["trades_count"]
        .as_u64()
        .context("qualification report omitted trade count")? as usize;

    let evidence_recorded = report_json["trusted_evidence_passed"].as_bool() == Some(true)
        && report_json["trusted_evidence_record_id"].as_str().is_some();
    let (qualified_for_mainnet, verdict_label, blocking_reasons) = match verdict {
        StrategyAcceptanceVerdict::EligibleForMonitoredPilot { .. } if evidence_recorded => {
            (true, "QUALIFIED_FOR_PILOT".to_string(), Vec::new())
        }
        StrategyAcceptanceVerdict::EligibleForMonitoredPilot { .. } => (
            false,
            "PASS_WITHOUT_QUALIFICATION_RECORD".into(),
            vec!["A trusted historical qualification record was not written.".into()],
        ),
        StrategyAcceptanceVerdict::RejectedKeepDisabled { reasons } => {
            (false, "NO_QUALIFIED_STRATEGY".to_string(), reasons)
        }
    };

    let explanation = if qualified_for_mainnet {
        format!(
            "Candidate '{best_id}' passed holdout ({holdout_return_pct:+.2}%) and walk-forward OOS ({wf_mean_oos_pct:+.2}%) checks."
        )
    } else if verdict_label == "PASS_WITHOUT_QUALIFICATION_RECORD" {
        format!("Candidate '{best_id}' passed the historical checks. Mainnet use requires a trusted qualification record.")
    } else if network.is_testnet() {
        format!(
            "Mainnet OOS criteria not met ({holdout_return_pct:+.2}% holdout, {wf_mean_oos_pct:+.2}% WF OOS); artifact saved for autonomous Testnet sandbox execution only."
        )
    } else {
        format!(
            "Candidate '{best_id}' missed the Mainnet historical thresholds with {holdout_return_pct:+.2}% holdout and {wf_mean_oos_pct:+.2}% walk-forward OOS."
        )
    };

    if let Some(t) = task {
        t.finish(true, explanation.clone());
    }

    Ok(AutonomousResearchOutcome {
        network,
        qualified_for_mainnet,
        verdict_label,
        recommended_strategy_id: best_id,
        recommended_config_sha3: config_sha3,
        strategy_artifact_path: artifact_path,
        evaluated_bars: ts.len(),
        holdout_return_pct,
        wf_mean_oos_pct,
        max_drawdown_pct,
        profit_factor,
        trades_count,
        explanation,
        blocking_reasons,
    })
}

/// Runs isolated autonomous research against live Hyperliquid public `/info` market history.
pub fn run_autonomous_research_cycle(
    network: TradingNetwork,
    symbols: &[String],
    output_dir: &Path,
    trust_store: Option<&TrustStore>,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
) -> Result<AutonomousResearchOutcome> {
    run_research_with_capital(
        network,
        symbols,
        output_dir,
        trust_store,
        cancel,
        task,
        None,
    )
}

pub(crate) fn run_research_with_capital(
    network: TradingNetwork,
    symbols: &[String],
    output_dir: &Path,
    trust_store: Option<&TrustStore>,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
    available_capital: Option<rust_decimal::Decimal>,
) -> Result<AutonomousResearchOutcome> {
    let mut exec = ExecutionModelConfig::default();
    if let Some(capital) = available_capital {
        use rust_decimal::prelude::ToPrimitive;
        exec.initial_equity = capital
            .to_f64()
            .filter(|v| *v > 0.0)
            .context("Wallet research requires positive verified available capital")?;
    }
    if let Some(t) = task {
        t.update(
            10,
            format!(
                "Fetching public {} market candles & funding",
                network.label()
            ),
        );
    }
    let ds = fetch_public_market_dataset(network, symbols, "1h", 720, cancel)?;
    evaluate_dataset_with_execution(&ds, network, output_dir, trust_store, cancel, task, exec)
}

/// Runs functional Testnet qualification using the isolated Testnet `TreasuryStore` (zero CLI,
/// zero env vars, never reads Mainnet Treasury credentials) and records the proof in `trust_store`.
pub fn run_auto_testnet_qualification(
    testnet_store: &TreasuryStore,
    trust_store: &TrustStore,
    work_root: &Path,
    notional_usd: f64,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
) -> Result<TestnetQualifyReport> {
    run_auto_testnet_qualification_for_wallet(
        testnet_store,
        trust_store,
        work_root,
        notional_usd,
        cancel,
        task,
        None,
    )
}

pub(crate) fn run_auto_testnet_qualification_for_wallet(
    testnet_store: &TreasuryStore,
    trust_store: &TrustStore,
    work_root: &Path,
    notional_usd: f64,
    cancel: &AtomicBool,
    task: Option<&TaskCancelHandle>,
    reviewed_identity: Option<(&str, &str)>,
) -> Result<TestnetQualifyReport> {
    ensure!(
        !cancel.load(Ordering::SeqCst),
        "testnet qualification cancelled"
    );
    crate::testnet_qualify::validate_proof_budget(notional_usd)?;
    let profile = testnet_store.load_profile()?.ok_or_else(|| {
        anyhow!("Configure and authorize a Testnet wallet before running functional proof")
    })?;
    ensure!(
        reviewed_identity.is_none_or(|(wallet, signer)| profile.dedicated_wallet_address.eq_ignore_ascii_case(wallet)
            && profile.derived_signer_address.eq_ignore_ascii_case(signer)),
        "The Testnet wallet or signer changed after review. Verify the dedicated wallet again before running proof."
    );
    ensure!(
        testnet_store.has_protected_key() && profile.wallet_authorized && profile.risk_acknowledged,
        "Testnet Treasury wallet must be authorized with risk disclosure acknowledged"
    );
    ensure!(
        !profile.emergency_suspended,
        "Testnet Treasury emergency suspension active"
    );

    // Use the same Treasury-scoped ownership lock as the supervised worker.
    // Keep it across discovery, entry, recovery and the final residual check.
    let _ownership = crate::ownership::AccountOwnership::acquire(
        &testnet_store.root().join("ownership"),
        &profile.dedicated_wallet_address,
    )
    .context("Cannot run Testnet proof while another Hydra controller owns this wallet")?;

    let mut app_cfg = AppConfig::from_embedded_defaults(work_root)?;
    app_cfg.live_trading = true;
    app_cfg.hl_account_address = Some(profile.dedicated_wallet_address.clone());

    let mainnet_peer = TreasuryStore::default_store().ok();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    if let Some(t) = task {
        t.update(20, "Connecting isolated TestnetSandbox adapter");
    }
    let report = rt.block_on(async move {
        let adapter = crate::adapters::hyperliquid::HyperliquidAdapter::new_testnet_from_store(
            &app_cfg,
            testnet_store,
            mainnet_peer.as_ref(),
        )
        .await?;
        let venue: Arc<dyn crate::adapters::VenueAdapter> = Arc::new(adapter);
        ensure!(
            venue.account_identity().is_some_and(|(wallet, signer)| {
                wallet.eq_ignore_ascii_case(&profile.dedicated_wallet_address)
                    && signer.eq_ignore_ascii_case(&profile.derived_signer_address)
            }),
            "The Testnet adapter does not match the reviewed wallet and signer"
        );
        let constraints = venue.instrument_constraints().await?;
        let budget = rust_decimal::Decimal::try_from(notional_usd)?;
        let positions = venue.open_positions().await?;
        let protective_stops = venue.list_protective_stops().await?;
        let open_orders = venue.open_exchange_orders().await?;
        let preferred = ["BTC", "ETH", "SOL"];
        let candidates = preferred.into_iter().chain(
            constraints.keys().map(String::as_str).filter(|symbol| !preferred.contains(symbol)),
        );
        let mut selected = None;
        for (symbol, constraint) in candidates
            .filter_map(|symbol| constraints.get(symbol).map(|constraint| (symbol, constraint)))
            .filter(|(symbol, constraint)| {
                constraint.min_notional_usd <= budget
                    && !positions.iter().any(|p| p.symbol.eq_ignore_ascii_case(symbol) && p.size.abs() > 1e-12)
                    && !protective_stops.iter().any(|stop| stop.symbol.eq_ignore_ascii_case(symbol))
                    && !open_orders.iter().any(|order| order.symbol.eq_ignore_ascii_case(symbol))
            })
            .take(8)
        {
            ensure!(!cancel.load(Ordering::SeqCst), "testnet qualification cancelled");
            if let Ok(snapshot) = venue.snapshot(symbol, 4).await {
                if crate::testnet_qualify::size_proof_entry(constraint, snapshot.mid, budget).is_ok() {
                    selected = Some(symbol.to_string());
                    break;
                }
            }
        }
        let symbol = selected.ok_or_else(|| anyhow!(
            "No checked Testnet market had a usable price, no open position or resting orders, and a precision-valid entry within the ${budget} proof budget."
        ))?;
        ensure!(!cancel.load(Ordering::SeqCst), "testnet qualification cancelled");

        let params = TestnetScenarioParams {
            account: profile.dedicated_wallet_address,
            signer: profile.derived_signer_address,
            symbol,
            requested_max_notional_usd: notional_usd,
            trust_fingerprint: "autonomous_cockpit_testnet_proof".into(),
        };
        let artifact = work_root.join("testnet_qualify_report.json");
        run_testnet_scenario(&params, venue, work_root, trust_store, Some(&artifact)).await
    })?;
    if let Some(t) = task {
        t.finish(
            report.scenario_passed,
            format!(
                "Testnet functional proof passed={} position flat={} no resting orders={}",
                report.scenario_passed, report.zero_residual_exposure, report.zero_residual_orders
            ),
        );
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration as ChronoDuration;

    #[test]
    fn proof_refuses_replaced_wallet_before_creating_work_directory() {
        let root = tempfile::tempdir().unwrap();
        let testnet = TreasuryStore::new(root.path().join("testnet"));
        let mainnet = TreasuryStore::new(root.path().join("mainnet"));
        let test_key = format!("0x{:064x}", 1);
        let replacement = crate::hyperliquid_wire::derive_address(&test_key).unwrap();
        testnet
            .save_offering_for_network(
                TradingNetwork::Testnet,
                Some(&mainnet),
                &replacement,
                &test_key,
                true,
                true,
            )
            .unwrap();
        let work = root.path().join("proof");
        let trust = TrustStore::at_root(root.path().join("trust"));
        let error = run_auto_testnet_qualification_for_wallet(
            &testnet,
            &trust,
            &work,
            19.88,
            &AtomicBool::new(false),
            None,
            Some(("0x0000000000000000000000000000000000000001", &replacement)),
        )
        .unwrap_err();
        assert!(error.to_string().contains("changed after review"));
        assert!(!work.exists());
    }

    fn sample_dataset(drift: f64, bars: usize) -> MultiMarketDataset {
        let start = Utc::now() - ChronoDuration::hours(bars as i64 + 5);
        let mut sym_bars = Vec::with_capacity(bars);
        let mut px = 100.0f64;
        for i in 0..bars {
            let cyc = if i % 4 == 0 { -0.45 } else { drift };
            let next = (px * (1.0 + cyc / 100.0)).max(10.0);
            sym_bars.push(Candle {
                ts: start + ChronoDuration::hours(i as i64),
                open: px,
                high: px.max(next) * 1.003,
                low: px.min(next) * 0.997,
                close: next,
                volume: 5_000.0,
            });
            px = next;
        }
        MultiMarketDataset {
            bars_by_symbol: BTreeMap::from([("BTC".into(), sym_bars)]),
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

    #[test]
    fn task_registry_stops_nonessential_without_interrupting_essential_tasks() {
        let reg = TaskRegistry::new();
        let eng = reg.register("engine", TaskKind::EngineWorker, "live worker");
        let sup = reg.register("sup", TaskKind::EngineSupervisor, "watchdog");
        let res = reg.register("res", TaskKind::AutonomousResearch, "nsga2 search");
        let disc = reg.register("disc", TaskKind::MarketDiscovery, "wallet scan");

        let stopped = reg.stop_nonessential_tasks();
        assert_eq!(stopped, 2);
        assert!(res.is_cancelled());
        assert!(disc.is_cancelled());
        assert!(!eng.is_cancelled());
        assert!(!sup.is_cancelled());
    }

    #[test]
    fn resource_monitor_throttles_on_latency_or_ram_pressure() {
        let nominal = ResourceMonitor::compute_throttle(60, 14.0, 25, Some(8192), Some(55.0));
        assert!(!nominal.active);
        assert_eq!(nominal.recommended_frame_cap, 60);

        let stressed = ResourceMonitor::compute_throttle(60, 58.0, 900, Some(512), Some(95.0));
        assert!(stressed.active);
        assert!(stressed.pause_background_research);
        assert!(stressed.recommended_frame_cap <= 30);
    }

    #[test]
    fn resource_monitor_sample_with_host_is_nonblocking() {
        let mut mon = ResourceMonitor::new(144);
        let t0 = Instant::now();
        for _ in 0..100 {
            let snap = mon.sample_with_host(None, 7.0, 10);
            assert!(snap.logical_cores >= 1);
            assert!(!snap.throttle.active);
        }
        assert!(
            t0.elapsed() < Duration::from_millis(25),
            "sample_with_host took {:?} across 100 iterations",
            t0.elapsed()
        );
    }

    #[test]
    fn saved_mainnet_strategy_requires_current_evidence_for_its_exact_content() {
        use crate::trusted_evidence::TrustedEvidenceKind;

        let root = tempfile::tempdir().unwrap();
        let trust = TrustStore::at_root(root.path().join("trust"));
        let cancel = AtomicBool::new(false);
        let config = UnifiedStrategyConfig::default();
        let digest = config.config_sha3().unwrap();
        let path = root
            .path()
            .join(format!("autonomous_strategy_mainnet_{digest}.json"));
        std::fs::write(&path, serde_json::to_vec(&config).unwrap()).unwrap();
        assert!(find_qualified_mainnet_strategy(root.path(), &trust, &cancel).is_none());

        // Synthetic evidence stays inside the temporary test TrustStore.
        let dataset = "a".repeat(64);
        let artifact = serde_json::json!({
            "verdict": {"verdict": "eligible_for_monitored_pilot"},
            "config_sha3": digest,
            "dataset_sha3_256": dataset,
        });
        let record = trust
            .record_checked(
                TrustedEvidenceKind::HistoricalOosQualification,
                &serde_json::to_vec(&artifact).unwrap(),
                &digest,
                &dataset,
                true,
                "temporary offline test fixture",
                Utc::now().timestamp_millis(),
            )
            .unwrap();
        assert_eq!(
            find_qualified_mainnet_strategy(root.path(), &trust, &cancel),
            Some((path, digest)),
        );
        trust.revoke(&record.record_id).unwrap();
        assert!(find_qualified_mainnet_strategy(root.path(), &trust, &cancel).is_none());
    }

    #[test]
    fn wallet_research_uses_available_capital_for_its_holdout() {
        let tmp = tempfile::tempdir().unwrap();
        let ds = sample_dataset(0.12, 160);
        let cancel = AtomicBool::new(false);
        let report = evaluate_dataset_with_execution(
            &ds,
            TradingNetwork::Mainnet,
            tmp.path(),
            None,
            &cancel,
            None,
            ExecutionModelConfig {
                initial_equity: 19.88,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(report.trades_count, 0);
        assert!(!report.qualified_for_mainnet);
    }

    #[test]
    fn autonomous_research_saves_artifact_and_stays_honest_on_unprofitable_data() {
        let tmp = tempfile::tempdir().unwrap();
        let ds = sample_dataset(-0.12, 160);
        let cancel = AtomicBool::new(false);
        let trust = TrustStore::at_root(tmp.path().join("trust"));
        let out = evaluate_dataset_autonomously(
            &ds,
            TradingNetwork::Mainnet,
            tmp.path(),
            Some(&trust),
            &cancel,
            None,
        )
        .unwrap();
        assert!(out.strategy_artifact_path.is_file());
        let config = UnifiedStrategyConfig::load_artifact(&out.strategy_artifact_path).unwrap();
        assert_eq!(config.pilot_strategy_ids().count(), 1);
        assert!(!out.qualified_for_mainnet);
        assert_eq!(out.verdict_label, "NO_QUALIFIED_STRATEGY");
        let record_count = std::fs::read_dir(trust.root().join("historical_oos"))
            .unwrap()
            .count();
        assert_eq!(
            record_count, 1,
            "one frozen candidate may consume the outer holdout"
        );

        let mut changed_holdout = ds.clone();
        for bars in changed_holdout.bars_by_symbol.values_mut() {
            for bar in bars.iter_mut().skip(110) {
                bar.open *= 1.25;
                bar.high *= 1.25;
                bar.low *= 1.25;
                bar.close *= 1.25;
            }
        }
        let rerun = evaluate_dataset_autonomously(
            &changed_holdout,
            TradingNetwork::Mainnet,
            tmp.path(),
            None,
            &cancel,
            None,
        )
        .unwrap();
        assert_eq!(out.recommended_config_sha3, rerun.recommended_config_sha3);
    }
}
