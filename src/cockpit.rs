//! Native read-only command center. Signing and execution are deliberately absent.
use crate::telemetry::{self, TelemetrySnapshot};
use eframe::egui::{self, Color32, FontId, Pos2, RichText, Sense, Stroke, Vec2};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, SyncSender},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

const BG: Color32 = Color32::from_rgb(4, 6, 12);
const PANEL: Color32 = Color32::from_rgb(9, 11, 21);
const SURFACE: Color32 = Color32::from_rgb(14, 17, 30);
const TEXT: Color32 = Color32::from_rgb(224, 236, 246);
const MUTED: Color32 = Color32::from_rgb(138, 146, 174);
const AMETHYST: Color32 = Color32::from_rgb(179, 116, 250);
const EMERALD: Color32 = Color32::from_rgb(58, 232, 165);
const CYAN: Color32 = Color32::from_rgb(54, 205, 245);
const AMBER: Color32 = Color32::from_rgb(246, 188, 83);
const HEADS: [(&str, &str, Color32); 7] = [
    ("HUNTER", "Market surveillance & radar", CYAN),
    (
        "FANG",
        "Strategy planning & grids",
        Color32::from_rgb(247, 95, 105),
    ),
    (
        "COGNITION",
        "Regime inference & shadow",
        Color32::from_rgb(173, 133, 255),
    ),
    ("AEGIS", "Risk authority & shields", EMERALD),
    (
        "NEXUS",
        "Execution & ledger proof",
        Color32::from_rgb(73, 151, 255),
    ),
    (
        "ORACLE",
        "Backtesting & data audit",
        Color32::from_rgb(208, 199, 247),
    ),
    (
        "GENESIS",
        "Strategy evolution & Pareto",
        Color32::from_rgb(244, 127, 224),
    ),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Workspace {
    Overview,
    Treasury,
    Evolution,
    Head(usize),
    Positions,
    BlackBox,
    Source,
}
type SnapshotRead = (Arc<TelemetrySnapshot>, [String; 7]);

struct SnapshotResponse {
    path: PathBuf,
    source_missing: bool,
    result: Result<SnapshotRead, String>,
}

struct SynapsePollResult {
    public_session: Option<crate::paper_store::PaperSessionSummary>,
    demo_session: Option<crate::paper_store::PaperSessionSummary>,
    recent_events: Vec<crate::synapse_bus::SynapseEvent>,
    ipc_status: Option<crate::paper_service::PaperControlResponse>,
    status: String,
    error: Option<String>,
}

struct SynapseCockpitState {
    store: Option<crate::paper_store::PaperStore>,
    service_root: Option<PathBuf>,
    active_kind: crate::paper_store::PaperSessionKind,
    public_session: Option<crate::paper_store::PaperSessionSummary>,
    demo_session: Option<crate::paper_store::PaperSessionSummary>,
    ipc_status: Option<crate::paper_service::PaperControlResponse>,
    recent_events: Vec<crate::synapse_bus::SynapseEvent>,
    last_seen_event_seq: u64,
    last_poll: Instant,
    poll_rx: Option<Receiver<SynapsePollResult>>,
    poll_in_flight: bool,
    cmd_rx: Option<Receiver<Result<(), String>>>,
    confirm_reset_target: Option<String>,
    status: String,
    error: Option<String>,
}

impl Default for SynapseCockpitState {
    fn default() -> Self {
        let service_root = crate::paper_store::PaperStore::default_root().ok();
        let store = crate::paper_store::PaperStore::open_default().ok();
        Self {
            store,
            service_root,
            active_kind: crate::paper_store::PaperSessionKind::PublicPaper,
            public_session: None,
            demo_session: None,
            ipc_status: None,
            recent_events: Vec::new(),
            last_seen_event_seq: 0,
            last_poll: Instant::now() - Duration::from_secs(5),
            poll_rx: None,
            poll_in_flight: false,
            cmd_rx: None,
            confirm_reset_target: None,
            status: "IDLE · DURABLE SIMULATION STORE".into(),
            error: None,
        }
    }
}

impl SynapseCockpitState {
    fn active_session(&self) -> Option<&crate::paper_store::PaperSessionSummary> {
        match self.active_kind {
            crate::paper_store::PaperSessionKind::PublicPaper => self.public_session.as_ref(),
            crate::paper_store::PaperSessionKind::OfflineDemo => self.demo_session.as_ref(),
            crate::paper_store::PaperSessionKind::HistoricalReplay => None,
        }
    }

    fn request_refresh(&mut self, ctx: &egui::Context) {
        self.last_poll = Instant::now() - Duration::from_secs(5);
        ctx.request_repaint();
    }

    fn send_service_command(
        &mut self,
        ctx: &egui::Context,
        root: PathBuf,
        session_id: String,
        cmd: crate::paper_service::PaperControlCommand,
    ) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.cmd_rx = Some(rx);
        let ctx = ctx.clone();
        let _ = std::thread::Builder::new()
            .name("hydra-synapse-cmd".into())
            .spawn(move || {
                let res =
                    crate::paper_service::PaperServiceClient::send_command(&root, &session_id, cmd)
                        .map(|_| ())
                        .map_err(|e| format!("{e:#}"));
                let _ = tx.send(res);
                ctx.request_repaint();
            });
    }

    fn poll(
        &mut self,
        ctx: &egui::Context,
        frame_start: Instant,
        research_changed_at: &mut [Option<Instant>; 7],
    ) {
        if let Some(ref rx) = self.cmd_rx {
            match rx.try_recv() {
                Ok(Ok(())) => {
                    self.error = None;
                    self.cmd_rx = None;
                    self.last_poll = Instant::now() - Duration::from_secs(5);
                }
                Ok(Err(e)) => {
                    self.error = Some(e);
                    self.cmd_rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.cmd_rx = None;
                }
            }
        }

        let mut drained = None;
        let mut disconnected = false;
        if let Some(ref rx) = self.poll_rx {
            match rx.try_recv() {
                Ok(res) => drained = Some(res),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if let Some(res) = drained {
            self.poll_in_flight = false;
            self.poll_rx = None;
            if let Some(ps) = res.public_session {
                self.public_session = Some(ps);
            }
            if let Some(ds) = res.demo_session {
                self.demo_session = Some(ds);
            }
            let mut newest = self.last_seen_event_seq;
            for ev in &res.recent_events {
                if ev.event_id > self.last_seen_event_seq {
                    research_changed_at[ev.head.index()] = Some(frame_start);
                }
                newest = newest.max(ev.event_id);
            }
            self.last_seen_event_seq = newest;
            self.recent_events = res.recent_events;
            self.ipc_status = res.ipc_status;
            self.status = res.status;
            if let Some(err) = res.error {
                self.error = Some(err);
            }
        } else if disconnected {
            self.poll_in_flight = false;
            self.poll_rx = None;
        }

        if frame_start.duration_since(self.last_poll) >= Duration::from_millis(1500)
            && !self.poll_in_flight
        {
            self.last_poll = frame_start;
            self.poll_in_flight = true;
            let active_kind = self.active_kind;
            let service_root = self.service_root.clone();
            let (tx, rx) = mpsc::sync_channel(1);
            self.poll_rx = Some(rx);
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new()
                .name("hydra-synapse-poll".into())
                .spawn(move || {
                    let out = (|| -> SynapsePollResult {
                        let Ok(store) = crate::paper_store::PaperStore::open_default() else {
                            return SynapsePollResult {
                                public_session: None,
                                demo_session: None,
                                recent_events: Vec::new(),
                                ipc_status: None,
                                status: "PAPER STORE UNAVAILABLE".into(),
                                error: None,
                            };
                        };
                        let mut err_msg = None;
                        let public_session = match store.get_or_create_session(
                            crate::paper_store::PaperSessionKind::PublicPaper,
                            "Public Market Paper",
                            crate::paper_pipeline::SynapsePipelineConfig::default(),
                        ) {
                            Ok(s) => Some(s),
                            Err(e) => {
                                err_msg = Some(format!("Public paper store: {e:#}"));
                                None
                            }
                        };
                        let demo_session = match store.get_or_create_session(
                            crate::paper_store::PaperSessionKind::OfflineDemo,
                            "Offline Synthetic Demo",
                            crate::paper_pipeline::SynapsePipelineConfig::default(),
                        ) {
                            Ok(s) => Some(s),
                            Err(e) => {
                                err_msg = Some(format!("Demo store: {e:#}"));
                                None
                            }
                        };
                        let active_sess = match active_kind {
                            crate::paper_store::PaperSessionKind::PublicPaper => {
                                public_session.as_ref()
                            }
                            crate::paper_store::PaperSessionKind::OfflineDemo => {
                                demo_session.as_ref()
                            }
                            crate::paper_store::PaperSessionKind::HistoricalReplay => None,
                        };
                        let recent_events = active_sess
                            .and_then(|s| store.load_recent_events(&s.session_id, 12).ok())
                            .unwrap_or_default();
                        let mut ipc_status = None;
                        let mut status = "IDLE · DURABLE SIMULATION STORE".to_string();
                        if let Some(sess) = active_sess {
                            if active_kind == crate::paper_store::PaperSessionKind::PublicPaper {
                                if let Some(ref root) = service_root {
                                    match crate::paper_service::PaperServiceClient::send_command(
                                        root,
                                        &sess.session_id,
                                        crate::paper_service::PaperControlCommand::Status,
                                    ) {
                                        Ok(resp) => {
                                            status = if resp.fault_reason.is_some()
                                                || resp.status == "faulted"
                                            {
                                                format!(
                                                    "SERVICE FAULTED (PID {}) · cycle {}",
                                                    resp.pid, resp.cycle_count
                                                )
                                            } else if resp.paused {
                                                format!(
                                                    "SERVICE PAUSED (PID {}) · cycle {}",
                                                    resp.pid, resp.cycle_count
                                                )
                                            } else if resp.stream_connected {
                                                format!(
                                                    "WS STREAM LIVE (PID {}) · cycle {}",
                                                    resp.pid, resp.cycle_count
                                                )
                                            } else if resp.fallback_rest_active {
                                                format!(
                                                    "REST FALLBACK (PID {}) · cycle {}",
                                                    resp.pid, resp.cycle_count
                                                )
                                            } else {
                                                format!(
                                                    "SERVICE ACTIVE (PID {}) · cycle {}",
                                                    resp.pid, resp.cycle_count
                                                )
                                            };
                                            ipc_status = Some(resp);
                                        }
                                        Err(_) => {
                                            status = format!(
                                                "{} · {} (cycle {})",
                                                sess.kind.label(),
                                                sess.status.as_str().to_uppercase(),
                                                sess.cycle_count
                                            );
                                        }
                                    }
                                }
                            } else {
                                status = format!(
                                    "SYNTHETIC FIXTURE · cycle {} ({} stored)",
                                    sess.cycle_count,
                                    sess.status.as_str()
                                );
                            }
                        }
                        SynapsePollResult {
                            public_session,
                            demo_session,
                            recent_events,
                            ipc_status,
                            status,
                            error: err_msg,
                        }
                    })();
                    let _ = tx.send(out);
                    ctx.request_repaint();
                });
        }
    }
}

struct EngineIpcTaskReq {
    network_generation: u64,
    is_poll: bool,
    root: PathBuf,
    id: String,
    nonce: u64,
    cmd: crate::engine_ipc::EngineControlCommand,
    expected_worker_pid: Option<u32>,
}

struct EngineIpcTaskResp {
    network_generation: u64,
    is_poll: bool,
    result: Result<crate::engine_ipc::EngineControlResponse, String>,
}

#[derive(Clone, Copy)]
enum PreparationResearch {
    InitialPreparation,
    InitialPublicPreparation,
    RecurringPreparation,
}

#[derive(Debug, PartialEq, Eq)]
enum ResearchDiscoveryStatus {
    Waiting,
    RefreshFailed,
    Ready { reuse_saved: bool },
}

impl PreparationResearch {
    fn status(
        self,
        verifying: bool,
        verification_failed: bool,
        venue_verified: bool,
    ) -> ResearchDiscoveryStatus {
        if matches!(self, Self::InitialPublicPreparation) {
            ResearchDiscoveryStatus::Ready { reuse_saved: true }
        } else if verifying {
            ResearchDiscoveryStatus::Waiting
        } else if verification_failed {
            ResearchDiscoveryStatus::RefreshFailed
        } else if venue_verified {
            ResearchDiscoveryStatus::Ready {
                reuse_saved: matches!(self, Self::InitialPreparation),
            }
        } else {
            ResearchDiscoveryStatus::Waiting
        }
    }
}

#[test]
fn preparation_research_waits_for_successful_market_discovery() {
    use PreparationResearch::{InitialPreparation, InitialPublicPreparation, RecurringPreparation};
    use ResearchDiscoveryStatus::{Ready, RefreshFailed, Waiting};

    for preparation in [InitialPreparation, RecurringPreparation] {
        assert_eq!(preparation.status(false, false, false), Waiting);
        assert_eq!(preparation.status(true, false, false), Waiting);
        assert_eq!(preparation.status(true, false, true), Waiting);
        assert_eq!(preparation.status(false, true, false), RefreshFailed);
    }
    assert_eq!(
        InitialPublicPreparation.status(false, false, false),
        Ready { reuse_saved: true }
    );
    assert_eq!(
        InitialPreparation.status(false, false, true),
        Ready { reuse_saved: true }
    );
    assert_eq!(
        RecurringPreparation.status(false, false, true),
        Ready { reuse_saved: false }
    );
}

#[derive(Clone, PartialEq, Eq)]
struct VerifiedWalletScope {
    wallet: String,
    signer: String,
    available_capital: rust_decimal::Decimal,
}

struct ResearchJob {
    generation: u64,
    wallet_scope: Option<VerifiedWalletScope>,
    cancel: Arc<AtomicBool>,
    receiver: Receiver<Result<ResearchJobResult, String>>,
}

enum ResearchJobResult {
    Evaluated {
        outcome: Box<crate::autonomy::AutonomousResearchOutcome>,
        proposed_config: Option<Box<crate::fang_engine::UnifiedStrategyConfig>>,
    },
    RestoredMainnet {
        path: PathBuf,
        digest: String,
        config: Box<crate::fang_engine::UnifiedStrategyConfig>,
    },
}

fn load_verified_research_config(
    path: &std::path::Path,
    digest: &str,
) -> anyhow::Result<Box<crate::fang_engine::UnifiedStrategyConfig>> {
    let config = crate::fang_engine::UnifiedStrategyConfig::load_artifact(path)?;
    anyhow::ensure!(
        config.config_sha3()? == digest,
        "The researched strategy changed. Run preparation again."
    );
    Ok(Box::new(config))
}

struct ApprovedPilotScope {
    limits: crate::live_gate::MonitoredPilotLimits,
    consent: String,
    expected_strategy: String,
    expected_risk: String,
    wallet: VerifiedWalletScope,
}

struct PendingActivation {
    network: crate::treasury::TradingNetwork,
    approval: ApprovedPilotScope,
    deadline: Instant,
    worker_pid: Option<u32>,
}

struct BoundaryProposal {
    wallet: String,
    discovery_at: String,
    hold: Option<String>,
    applied_limits: Option<crate::live_gate::MonitoredPilotLimits>,
}

const PREPARATION_INTERVAL: Duration = Duration::from_secs(15 * 60);
const PAPER_READINESS_RECHECK: Duration = Duration::from_secs(5);

fn worker_activation_hold(
    state: &crate::engine_ipc::EngineControlResponse,
    now_ms: i64,
) -> Option<&'static str> {
    if !state.ok || state.supervisor_pid.is_none() || !state.supervisor_alive {
        Some("The worker is waiting for a healthy Watchdog connection.")
    } else if state.emergency_suspended || state.breaker_latched {
        Some("The worker has an emergency or risk hold.")
    } else if state.account_masked.is_empty() {
        Some("This is an observation-only worker. Shut it down before arming a session.")
    } else if state.pilot_active {
        Some("A supervised session is already active on this worker.")
    } else if state.engine_ticks == 0 {
        Some("Waiting for the worker's first recovery tick.")
    } else if !crate::engine_worker::activation_tick_is_fresh(state.last_tick_ms, now_ms) {
        Some("The worker has not completed a recent engine tick.")
    } else if state.unresolved_intents != 0 || state.recovery_status != "clean" {
        Some("The worker still has recovery or settlement work to resolve.")
    } else if !state.protective_stops_verified {
        Some("The worker has not verified protective stops.")
    } else {
        None
    }
}

fn startup_hold_can_clear(state: &crate::engine_ipc::EngineControlResponse) -> bool {
    state.ok
        && !state.emergency_suspended
        && !state.breaker_latched
        && !state.pilot_active
        && !state.account_masked.is_empty()
}

#[cfg(test)]
#[test]
fn cockpit_waits_for_worker_recovery_and_protection() {
    let mut state: crate::engine_ipc::EngineControlResponse =
        serde_json::from_value(serde_json::json!({
            "ok": true, "engine_id": "fixture", "pid": 1, "mode": "OBSERVATION",
            "emergency_suspended": false, "breaker_latched": false, "open_positions": 0,
            "unresolved_intents": 0, "protective_stops_verified": false,
            "maintenance_ready": false, "message": "", "timestamp_ms": 0,
            "supervisor_pid": 2, "supervisor_alive": true, "account_masked": "fixture",
        }))
        .unwrap();
    assert_eq!(
        worker_activation_hold(&state, 1_000),
        Some("Waiting for the worker's first recovery tick.")
    );
    state.engine_ticks = 1;
    state.last_tick_ms = 1_000;
    state.recovery_status = "clean".into();
    assert_eq!(
        worker_activation_hold(&state, 1_000),
        Some("The worker has not verified protective stops.")
    );
    assert!(startup_hold_can_clear(&state));
    state.breaker_latched = true;
    assert!(!startup_hold_can_clear(&state));
    state.breaker_latched = false;
    state.pilot_active = true;
    assert!(!startup_hold_can_clear(&state));
    state.pilot_active = false;
    state.protective_stops_verified = true;
    assert_eq!(worker_activation_hold(&state, 1_000), None);
    assert!(worker_activation_hold(&state, 31_001).is_some());
    state.unresolved_intents = 1;
    assert!(worker_activation_hold(&state, 1_000).is_some());
    state.unresolved_intents = 0;
    state.supervisor_alive = false;
    assert!(worker_activation_hold(&state, 1_000).is_some());
}

fn cockpit_repaint_period(reduced_motion: bool, minimized: bool, target_fps: u32) -> Duration {
    if reduced_motion {
        return Duration::from_secs(1);
    }
    let target_fps = if minimized { 15 } else { target_fps };
    Duration::from_secs_f64(1.0 / f64::from(target_fps))
}

fn drawer_animation_step(height: f32, target: f32, elapsed_seconds: f32) -> f32 {
    let remaining = (1.0_f32 - 0.22).powf(elapsed_seconds.clamp(0.0, 0.1) * 60.0);
    target + (height - target) * remaining
}

#[test]
fn drawer_animation_moves_the_same_distance_at_different_frame_rates() {
    let at_60 = drawer_animation_step(200.0, 400.0, 1.0 / 60.0);
    let half = drawer_animation_step(200.0, 400.0, 1.0 / 120.0);
    let at_120 = drawer_animation_step(half, 400.0, 1.0 / 120.0);
    assert!((at_60 - 244.0).abs() < 0.001);
    assert!((at_60 - at_120).abs() < 0.001);
    assert_eq!(drawer_animation_step(200.0, 400.0, 0.0), 200.0);
}

fn cockpit_repaint_delay(period: Duration, elapsed: Duration, predicted_dt: f32) -> Duration {
    // egui subtracts predicted_dt from the requested delay. At the default
    // 60 Hz this can erase the whole delay and run at the monitor refresh rate.
    let prediction = Duration::try_from_secs_f32(predicted_dt).unwrap_or_default();
    period.saturating_sub(elapsed).saturating_add(prediction)
}

#[test]
fn cockpit_repaint_delay_preserves_remaining_budget_after_egui_prediction() {
    let period = cockpit_repaint_period(false, false, 60);
    let elapsed = Duration::from_millis(3);
    let predicted_dt = 1.0 / 60.0;
    let prediction = Duration::from_secs_f32(predicted_dt);
    let requested = cockpit_repaint_delay(period, elapsed, predicted_dt);
    assert_eq!(requested - prediction, period - elapsed);
    assert_eq!(
        cockpit_repaint_delay(period, period * 2, predicted_dt),
        prediction
    );
}

#[test]
fn cockpit_repaint_budget_preserves_visible_cadence_and_throttles_minimized_windows() {
    assert_eq!(
        cockpit_repaint_period(false, false, 60),
        Duration::from_secs_f64(1.0 / 60.0)
    );
    assert_eq!(
        cockpit_repaint_period(false, true, 144),
        Duration::from_secs_f64(1.0 / 15.0)
    );
    assert_eq!(
        cockpit_repaint_period(true, false, 144),
        Duration::from_secs(1)
    );
}

fn entry_hold_explanation(reason: &str) -> &str {
    match reason {
        "emergency_suspended" => "Emergency suspension is active. Hydra is holding new orders.",
        "unresolved_recovery_or_settlement_hold" => {
            "Hydra is reconciling unresolved orders or settlement before it can open new positions."
        }
        "unprotected_position_hold" => {
            "Hydra must verify protection for its open positions before it can open new ones."
        }
        "aegis_breaker_latched" => "AEGIS has paused new entries through its risk breaker.",
        "entries_paused_by_owner" => "The owner paused new entries.",
        "pilot_lease_or_session_expired" => "The approved session or supervision lease expired.",
        "pilot_daily_loss_limit" => "The approved daily loss limit has been reached.",
        "pilot_session_loss_limit" => "The approved session loss limit has been reached.",
        "no_active_restricted_pilot_grant" | "no_active_autonomous_session_grant" => {
            "Hydra is waiting for an approved trading session before opening positions."
        }
        _ if reason.starts_with("mode_") && reason.ends_with("_entries_disabled") => {
            "The current operating mode does not allow exchange entries."
        }
        _ => reason,
    }
}

pub struct Cockpit {
    started: Instant,
    minimized: bool,
    last_frame: Option<Instant>,
    last_frame_number: Option<u64>,
    frame_stats: crate::leviathan_state::FrameStats,
    log_frame_sample: bool,
    displayed_frame_summary: Option<crate::leviathan_state::FrameSummary>,
    last_performance_sample: Option<Instant>,
    quality: crate::leviathan_scene::SceneQuality,
    effective_quality: crate::leviathan_scene::SceneQuality,
    adaptive_lod: bool,
    reduced_motion: bool,
    frame_limit: u32,
    details_height: f32,
    target_details_height: f32,
    hovered_head: Option<usize>,
    show_graphics: bool,
    borderless: bool,
    renderer: String,
    wgpu_atmosphere: bool,
    #[cfg(feature = "desktop-wgpu")]
    gpu_timing: Option<crate::leviathan_renderer_3d::GpuTimingHandle>,
    camera: crate::leviathan_3d_math::LeviathanCamera,
    orbit: crate::leviathan_3d_math::OrbitState,
    camera_focus_enabled: bool,
    last_camera_time: f32,
    awareness: crate::leviathan_awareness::AwarenessEngine,
    spatial: crate::leviathan_spatial::SpatialWorkspaceManager,
    spatial_prefs: crate::leviathan_spatial::SpatialPreferences,
    last_head_world: [crate::leviathan_3d_math::Vec3; 7],
    last_heart_world: crate::leviathan_3d_math::Vec3,
    last_awareness: Option<crate::leviathan_3d_math::AwarenessPose>,
    active_head_orbit: Option<usize>,
    spatial_blocker_rects: Vec<egui::Rect>,
    research_changed_at: [Option<Instant>; 7],
    offering_pulse_at: Option<Instant>,
    synapse: SynapseCockpitState,
    selected_network: crate::treasury::TradingNetwork,
    base_data_dir: PathBuf,
    engine_ipc_root: PathBuf,
    engine_ipc_id: String,
    engine_ipc_state: Option<crate::engine_ipc::EngineControlResponse>,
    engine_ipc_notice: Option<String>,
    engine_ipc_nonce: u64,
    last_engine_ipc_poll: Option<Instant>,
    engine_ipc_network_generation: u64,
    engine_ipc_tx: SyncSender<EngineIpcTaskReq>,
    engine_ipc_rx: Receiver<EngineIpcTaskResp>,
    engine_ipc_poll_in_flight: bool,
    task_registry: crate::autonomy::TaskRegistry,
    resource_monitor: crate::autonomy::ResourceMonitor,
    last_resource_snap: Option<crate::autonomy::ResourceSnapshot>,
    host_res_rx: Receiver<crate::watchdog::HostResourceSnapshot>,
    cached_host_resources: Option<crate::watchdog::HostResourceSnapshot>,
    host_targets: Arc<Mutex<(PathBuf, PathBuf)>>,
    stop_workers: Arc<AtomicBool>,
    auto_research_rx: Option<ResearchJob>,
    next_preparation_cycle: Option<Instant>,
    pending_preparation_research: Option<PreparationResearch>,
    next_paper_preparation_cycle: Option<Instant>,
    last_research_outcome: Option<crate::autonomy::AutonomousResearchOutcome>,
    auto_testnet_proof_rx: Option<Receiver<Result<String, String>>>,
    auto_testnet_proof_note: Option<String>,
    auto_public_paper_rx: Option<Receiver<Result<String, String>>>,
    auto_public_paper_note: Option<String>,
    pending_auto_activate: Option<PendingActivation>,
    boundaries_proposed_for_wallet: Option<BoundaryProposal>,
    owner_pause_reason: String,
    pilot_max_capital_usd: String,
    pilot_max_order_usd: String,
    pilot_max_pos_usd: String,
    pilot_max_agg_usd: String,
    pilot_max_positions: usize,
    pilot_max_leverage: String,
    pilot_max_daily_loss_usd: String,
    pilot_max_session_loss_usd: String,
    pilot_max_drawdown_ratio: String,
    pilot_duration_mins: u64,
    pilot_lease_mins: u64,
    pilot_symbols_csv: String,
    pilot_strategy_id_input: String,
    pilot_approved_scope: Option<ApprovedPilotScope>,
    pilot_close_confirm_input: String,

    treasury: crate::treasury_ui::TreasuryWorkspace,
    evolution: crate::evolution_ui::EvolutionWorkspace,
    research: crate::research_ui::ResearchWorkspace,
    hunter: crate::hunter_ui::HunterWorkspace,
    diagnostics: crate::diagnostics_ui::DiagnosticWorkspace,
    database_input: String,
    active_path: PathBuf,
    requests: SyncSender<PathBuf>,
    responses: Receiver<SnapshotResponse>,
    snapshot: Option<Arc<TelemetrySnapshot>>,
    snapshot_fingerprints: Option<[String; 7]>,
    source_missing: bool,
    error: Option<String>,
    loading: bool,
    paused: bool,
    last_request: Instant,
    last_received: Option<Instant>,
    workspace: Workspace,
    filter: String,
    animate_updates: bool,
    changed_at: [Option<Instant>; 7],
    fullscreen: bool,
}

impl Cockpit {
    pub fn configure_presentation(
        &mut self,
        quality: crate::leviathan_scene::SceneQuality,
        reduced_motion: bool,
        frame_limit: u32,
    ) {
        self.quality = quality;
        self.effective_quality = quality;
        self.reduced_motion = reduced_motion;
        self.frame_limit = frame_limit.clamp(15, 144);
        self.frame_stats.clear();
        self.displayed_frame_summary = None;
        self.last_performance_sample = None;
    }
    pub fn measured_frames(&self) -> Option<crate::leviathan_state::FrameSummary> {
        self.frame_stats.summary()
    }
    pub fn renderer_info(&self) -> &str {
        &self.renderer
    }

    pub fn new(cc: &eframe::CreationContext<'_>, path: PathBuf) -> Self {
        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = BG;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = Color32::from_rgb(6, 8, 16);
        visuals.override_text_color = Some(TEXT);
        visuals.selection.bg_fill = Color32::from_rgb(64, 38, 96);
        visuals.selection.stroke = Stroke::new(1.0, Color32::from_rgb(162, 114, 232));
        visuals.widgets.noninteractive.bg_fill = PANEL;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(38, 34, 62));
        visuals.widgets.inactive.bg_fill = SURFACE;
        visuals.widgets.inactive.weak_bg_fill = SURFACE;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgb(48, 42, 78));
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(24, 24, 46);
        visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(24, 24, 46);
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, Color32::from_rgb(138, 96, 212));
        visuals.widgets.active.bg_fill = Color32::from_rgb(44, 30, 74);
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, AMETHYST);
        cc.egui_ctx.set_visuals(visuals);
        let mut style = cc.egui_ctx.style_of(egui::Theme::Dark).as_ref().clone();
        style.spacing.item_spacing = Vec2::new(8.0, 6.0);
        style.spacing.button_padding = Vec2::new(10.0, 4.5);
        style
            .text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(13.0));
        style
            .text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(12.5));
        style
            .text_styles
            .insert(egui::TextStyle::Heading, FontId::proportional(19.5));
        style
            .text_styles
            .insert(egui::TextStyle::Monospace, FontId::monospace(12.0));
        cc.egui_ctx.set_style_of(egui::Theme::Dark, style);
        cc.egui_ctx.set_theme(egui::ThemePreference::Dark);

        #[cfg(feature = "desktop-wgpu")]
        let gpu_timing = crate::leviathan_renderer_3d::register_wgpu_3d_renderer(cc);
        #[cfg(feature = "desktop-wgpu")]
        let wgpu_atmosphere = gpu_timing.is_some();
        #[cfg(not(feature = "desktop-wgpu"))]
        let wgpu_atmosphere = false;

        let (requests, rx) = mpsc::sync_channel::<PathBuf>(1);
        let (tx, responses) = mpsc::sync_channel::<SnapshotResponse>(1);
        let ctx = cc.egui_ctx.clone();
        // At most one worker, one pending request and one bounded response.
        std::thread::Builder::new()
            .name("hydra-readonly-telemetry".into())
            .spawn(move || {
                while let Ok(path) = rx.recv() {
                    let result = telemetry::load_snapshot(&path, 256)
                        .map(|snapshot| {
                            let fingerprints = fingerprints(&snapshot);
                            (Arc::new(snapshot), fingerprints)
                        })
                        .map_err(|e| telemetry::redact_diagnostic(&format!("{e:#}")));
                    let source_missing = result.is_err() && matches!(path.try_exists(), Ok(false));
                    if tx
                        .send(SnapshotResponse {
                            path,
                            source_missing,
                            result,
                        })
                        .is_err()
                    {
                        break;
                    }
                    ctx.request_repaint();
                }
            })
            .expect("create read-only telemetry worker");
        let base_data_dir = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map(|p| p.to_path_buf())
            .unwrap_or_else(|| PathBuf::from("data"));
        let selected_network = crate::treasury::TradingNetwork::Testnet;
        let engine_ipc_root = base_data_dir.join(selected_network.slug()).join("engine");
        let engine_ipc_id = format!("leviathan-{}", selected_network.slug());
        let stop_workers = Arc::new(AtomicBool::new(false));
        let host_targets = Arc::new(Mutex::new((engine_ipc_root.clone(), path.clone())));
        let (host_res_tx, host_res_rx) =
            mpsc::sync_channel::<crate::watchdog::HostResourceSnapshot>(1);
        {
            let targets = host_targets.clone();
            let stop_flag = stop_workers.clone();
            let ctx_bg = cc.egui_ctx.clone();
            std::thread::Builder::new()
                .name("hydra-host-telemetry".into())
                .spawn(move || {
                    while !stop_flag.load(Ordering::Relaxed) {
                        let (root, db) = targets.lock().unwrap().clone();
                        let snap = crate::watchdog::measure_host_resources(&root, &db);
                        let _ = host_res_tx.try_send(snap);
                        ctx_bg.request_repaint();
                        for _ in 0..20 {
                            if stop_flag.load(Ordering::Relaxed) {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(250));
                        }
                    }
                })
                .expect("create host telemetry worker");
        }
        let (engine_ipc_tx, ipc_req_rx) = mpsc::sync_channel::<EngineIpcTaskReq>(16);
        let (ipc_resp_tx, engine_ipc_rx) = mpsc::sync_channel::<EngineIpcTaskResp>(32);
        {
            let stop_flag = stop_workers.clone();
            let ctx_bg = cc.egui_ctx.clone();
            std::thread::Builder::new()
                .name("hydra-engine-ipc".into())
                .spawn(move || {
                    while let Ok(req) = ipc_req_rx.recv() {
                        if stop_flag.load(Ordering::Relaxed) {
                            break;
                        }
                        let result = crate::engine_ipc::EngineIpcClient::send_command_for_worker(
                            &req.root,
                            &req.id,
                            req.nonce,
                            req.cmd,
                            req.expected_worker_pid,
                        )
                        .map_err(|e| format!("{e:#}"));
                        if ipc_resp_tx
                            .send(EngineIpcTaskResp {
                                network_generation: req.network_generation,
                                is_poll: req.is_poll,
                                result,
                            })
                            .is_err()
                        {
                            break;
                        }
                        ctx_bg.request_repaint();
                    }
                })
                .expect("create engine ipc worker");
        }
        let mut research = crate::research_ui::ResearchWorkspace::default();
        research.set_db_path(path.clone());
        let mut app = Self {
            started: Instant::now(),
            minimized: false,
            last_frame: None,
            last_frame_number: None,
            frame_stats: crate::leviathan_state::FrameStats::default(),
            log_frame_sample: std::env::var_os("HYDRA_LOG_FRAME_SAMPLE").is_some(),
            displayed_frame_summary: None,
            last_performance_sample: None,
            quality: crate::leviathan_scene::SceneQuality::High,
            effective_quality: crate::leviathan_scene::SceneQuality::High,
            adaptive_lod: true,
            reduced_motion: false,
            frame_limit: 60,
            details_height: 270.0,
            target_details_height: 270.0,
            hovered_head: None,
            show_graphics: false,
            borderless: true,
            renderer: crate::desktop_renderer::renderer_description(cc),
            wgpu_atmosphere,
            #[cfg(feature = "desktop-wgpu")]
            gpu_timing,
            camera: crate::leviathan_3d_math::LeviathanCamera::default(),
            orbit: {
                let mut o = crate::leviathan_3d_math::OrbitState::overview();
                o.auto_orbit =
                    crate::leviathan_spatial::SpatialPreferences::load_default().cinematic_orbit;
                o
            },
            camera_focus_enabled: true,
            last_camera_time: 0.0,
            awareness: crate::leviathan_awareness::AwarenessEngine::new(),
            spatial: crate::leviathan_spatial::SpatialWorkspaceManager::new(
                &crate::leviathan_spatial::SpatialPreferences::load_default(),
            ),
            spatial_prefs: crate::leviathan_spatial::SpatialPreferences::load_default(),
            last_head_world: std::array::from_fn(|i| {
                crate::leviathan_3d_math::LeviathanSkeleton::head_rest_specs()[i].3
            }),
            last_heart_world: crate::leviathan_3d_math::Vec3::new(0.0, -1.05, 0.54),
            last_awareness: None,
            active_head_orbit: None,
            spatial_blocker_rects: Vec::new(),
            research_changed_at: [None; 7],
            offering_pulse_at: None,
            synapse: SynapseCockpitState::default(),
            selected_network,
            base_data_dir,
            engine_ipc_root,
            engine_ipc_id,
            engine_ipc_state: None,
            engine_ipc_notice: None,
            engine_ipc_nonce: 1,
            last_engine_ipc_poll: None,
            engine_ipc_network_generation: 0,
            engine_ipc_tx,
            engine_ipc_rx,
            engine_ipc_poll_in_flight: false,
            task_registry: crate::autonomy::TaskRegistry::new(),
            resource_monitor: crate::autonomy::ResourceMonitor::new(60),
            last_resource_snap: None,
            host_res_rx,
            cached_host_resources: None,
            host_targets,
            stop_workers,
            auto_research_rx: None,
            next_preparation_cycle: None,
            pending_preparation_research: None,
            next_paper_preparation_cycle: None,
            last_research_outcome: None,
            auto_testnet_proof_rx: None,
            auto_testnet_proof_note: None,
            auto_public_paper_rx: None,
            auto_public_paper_note: None,
            pending_auto_activate: None,
            boundaries_proposed_for_wallet: None,
            owner_pause_reason: "Paused by owner".into(),
            pilot_max_capital_usd: "100".into(),
            pilot_max_order_usd: "25".into(),
            pilot_max_pos_usd: "25".into(),
            pilot_max_agg_usd: "50".into(),
            pilot_max_positions: 1,
            pilot_max_leverage: "1".into(),
            pilot_max_daily_loss_usd: "10".into(),
            pilot_max_session_loss_usd: "10".into(),
            pilot_max_drawdown_ratio: "0.10".into(),
            pilot_duration_mins: 60,
            pilot_lease_mins: 15,
            pilot_symbols_csv: "BTC,ETH".into(),
            pilot_strategy_id_input: "adaptive_ema_anchor".into(),
            pilot_approved_scope: None,
            pilot_close_confirm_input: String::new(),

            treasury: crate::treasury_ui::TreasuryWorkspace::default(),
            evolution: crate::evolution_ui::EvolutionWorkspace::default(),
            research,
            hunter: crate::hunter_ui::HunterWorkspace::default(),
            diagnostics: crate::diagnostics_ui::DiagnosticWorkspace::default(),
            database_input: path.display().to_string(),
            active_path: path,
            requests,
            responses,
            snapshot: None,
            snapshot_fingerprints: None,
            source_missing: false,
            error: None,
            loading: false,
            paused: false,
            last_request: Instant::now(),
            last_received: None,
            workspace: Workspace::Overview,
            filter: String::new(),
            animate_updates: true,
            changed_at: [None; 7],
            fullscreen: false,
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        if !self.loading && self.requests.try_send(self.active_path.clone()).is_ok() {
            self.loading = true;
            self.last_request = Instant::now();
        }
    }
    fn receive(&mut self) {
        while let Ok(response) = self.responses.try_recv() {
            self.loading = false;
            if response.path != self.active_path {
                // A source change during a read must still load the latest selection.
                self.refresh();
                continue;
            }
            self.source_missing = response.source_missing;
            match response.result {
                Ok((snapshot, fingerprints)) => {
                    let received_at = Instant::now();
                    if let Some(previous) = self.snapshot_fingerprints.as_ref() {
                        for (i, (before, after)) in previous.iter().zip(&fingerprints).enumerate() {
                            if before != after {
                                self.changed_at[i] = Some(received_at);
                            }
                        }
                    }
                    self.snapshot_fingerprints = Some(fingerprints);
                    self.snapshot = Some(snapshot);
                    self.error = None;
                    self.last_received = Some(received_at);
                }
                Err(error) => self.error = Some(error),
            }
        }
    }
    fn source_controls(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("SQLite source");
            ui.add(egui::TextEdit::singleline(&mut self.database_input).desired_width(420.0));
            if ui.button("Open read-only").clicked() {
                let path = PathBuf::from(self.database_input.trim());
                if path != self.active_path {
                    self.active_path = path;
                    self.snapshot = None;
                    self.snapshot_fingerprints = None;
                    self.source_missing = false;
                    self.error = None;
                    self.last_received = None;
                }
                self.refresh();
            }
            if ui.button("Refresh").clicked() {
                self.refresh();
            }
            ui.checkbox(&mut self.paused, "Pause viewer");
            ui.checkbox(&mut self.animate_updates, "Update pulses");
        });
        if let Some(error) = &self.error {
            ui.colored_label(AMBER, format!("SOURCE UNAVAILABLE · {error}"));
        } else if let Some(data) = &self.snapshot {
            ui.label(RichText::new(format!("Consistent read snapshot · {} · {} rows maximum per view · engine connectivity unverified",data.captured_at,data.row_limit)).small().color(MUTED));
        } else {
            ui.label(
                RichText::new(
                    "Choose an existing Hydra database. The viewer never creates or migrates it.",
                )
                .color(MUTED),
            );
        }
    }
    fn workspace_to_spatial_id(ws: Workspace) -> crate::leviathan_spatial::SpatialPanelId {
        use crate::leviathan_spatial::{GlobalPanelKind, SpatialPanelId};
        match ws {
            Workspace::Head(i) => SpatialPanelId::Head(i.min(6)),
            Workspace::Treasury => SpatialPanelId::Global(GlobalPanelKind::Treasury),
            Workspace::Evolution => SpatialPanelId::Global(GlobalPanelKind::Evolution),
            Workspace::Positions => SpatialPanelId::Global(GlobalPanelKind::Positions),
            Workspace::BlackBox => SpatialPanelId::Global(GlobalPanelKind::Timeline),
            Workspace::Source => SpatialPanelId::Global(GlobalPanelKind::Source),
            Workspace::Overview => SpatialPanelId::Global(GlobalPanelKind::Overview),
        }
    }

    fn spatial_id_to_workspace(id: crate::leviathan_spatial::SpatialPanelId) -> Workspace {
        use crate::leviathan_spatial::{GlobalPanelKind, SpatialPanelId};
        match id {
            SpatialPanelId::Head(i) => Workspace::Head(i.min(6)),
            SpatialPanelId::Global(GlobalPanelKind::Treasury) => Workspace::Treasury,
            SpatialPanelId::Global(GlobalPanelKind::Evolution) => Workspace::Evolution,
            SpatialPanelId::Global(GlobalPanelKind::Positions) => Workspace::Positions,
            SpatialPanelId::Global(GlobalPanelKind::Timeline) => Workspace::BlackBox,
            SpatialPanelId::Global(GlobalPanelKind::Source) => Workspace::Source,
            SpatialPanelId::Global(GlobalPanelKind::Overview)
            | SpatialPanelId::Global(GlobalPanelKind::Controls) => Workspace::Overview,
        }
    }

    fn open_workspace(&mut self, ws: Workspace) {
        self.workspace = ws;
        if matches!(ws, Workspace::Treasury | Workspace::Evolution) {
            self.target_details_height = self.target_details_height.max(460.0);
        }
        let id = Self::workspace_to_spatial_id(ws);
        self.spatial.open_exclusive_or_pinned(id);
        match ws {
            Workspace::Head(h) if self.camera_focus_enabled => {
                self.orbit = crate::leviathan_3d_math::OrbitState::for_head(
                    h,
                    self.last_head_world[h],
                    1.65,
                );
                self.orbit.auto_orbit = false;
                self.active_head_orbit = Some(h);
            }
            Workspace::Overview => {
                if self.active_head_orbit.is_some() {
                    self.orbit = crate::leviathan_3d_math::OrbitState::overview();
                    self.orbit.auto_orbit = self.spatial_prefs.cinematic_orbit;
                    self.active_head_orbit = None;
                }
            }
            _ => {}
        }
    }

    fn reset_spatial_and_camera(&mut self) {
        self.workspace = Workspace::Overview;
        self.active_head_orbit = None;
        self.orbit = crate::leviathan_3d_math::OrbitState::overview();
        self.orbit.auto_orbit = self.spatial_prefs.cinematic_orbit;
        self.spatial.reset_offsets();
        self.spatial.close_all_unpinned();
        self.spatial.sync_preferences(&mut self.spatial_prefs);
        self.spatial_prefs.save_default();
    }

    fn render_spatial_panel_body(
        &mut self,
        ui: &mut egui::Ui,
        id: crate::leviathan_spatial::SpatialPanelId,
    ) {
        if matches!(
            id,
            crate::leviathan_spatial::SpatialPanelId::Global(
                crate::leviathan_spatial::GlobalPanelKind::Controls
            )
        ) {
            self.graphics_controls(ui);
            return;
        }
        self.body(ui, Self::spatial_id_to_workspace(id));
    }

    fn render_spatial_dock(
        &mut self,
        ctx: &egui::Context,
        stage: egui::Rect,
        states: &[crate::leviathan_state::HeadState; 7],
    ) {
        use crate::leviathan_spatial::{GlobalPanelKind, SpatialPanelId};
        let dock_pos = Pos2::new(
            stage.left() + 14.0,
            (stage.bottom() - 62.0).max(stage.top() + 8.0),
        );
        let area_resp = egui::Area::new(egui::Id::new("leviathan-spatial-dock"))
            .fixed_pos(dock_pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                ui.spacing_mut().item_spacing = Vec2::new(5.0, 2.0);
                egui::Frame::NONE
                    .fill(Color32::from_rgba_unmultiplied(8, 10, 20, 212))
                    .stroke(Stroke::new(
                        1.0,
                        Color32::from_rgba_unmultiplied(150, 104, 224, 130),
                    ))
                    .corner_radius(egui::CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(8, 4))
                    .show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            for (i, (name, _, col)) in HEADS.iter().enumerate() {
                                let id = SpatialPanelId::Head(i);
                                let is_open =
                                    self.spatial.panels.iter().any(|p| p.id == id && p.open);
                                let c = if states[i].is_alert() { AMBER } else { *col };
                                if ui
                                    .selectable_label(
                                        is_open,
                                        RichText::new(*name).monospace().size(9.5).color(c),
                                    )
                                    .on_hover_text(format!(
                                        "{} · {} (Alt+{})",
                                        HEADS[i].0,
                                        states[i].label(),
                                        i + 1
                                    ))
                                    .clicked()
                                {
                                    if is_open && self.active_head_orbit == Some(i) {
                                        self.spatial.close_panel(id);
                                        self.open_workspace(Workspace::Overview);
                                    } else {
                                        self.open_workspace(Workspace::Head(i));
                                    }
                                }
                            }
                            ui.separator();
                            for g in GlobalPanelKind::ALL {
                                let id = SpatialPanelId::Global(g);
                                let is_open =
                                    self.spatial.panels.iter().any(|p| p.id == id && p.open);
                                if ui
                                    .selectable_label(
                                        is_open,
                                        RichText::new(g.label())
                                            .monospace()
                                            .size(10.0)
                                            .color(g.accent()),
                                    )
                                    .clicked()
                                {
                                    if is_open {
                                        self.spatial.close_panel(id);
                                    } else if g == GlobalPanelKind::Controls {
                                        self.spatial.open_exclusive_or_pinned(id);
                                    } else {
                                        self.open_workspace(Self::spatial_id_to_workspace(id));
                                    }
                                }
                            }
                        });
                    });
            });
        self.spatial_blocker_rects
            .push(area_resp.response.rect.expand(4.0));
    }

    fn render_spatial_panels(
        &mut self,
        ctx: &egui::Context,
        stage: egui::Rect,
        elapsed_s: f32,
        painter: &egui::Painter,
    ) {
        let projected = self.spatial.project_visible(
            stage,
            &self.camera,
            &self.last_head_world,
            self.last_heart_world,
        );
        crate::leviathan_spatial::paint_spatial_conduits(
            painter,
            stage,
            &projected,
            elapsed_s,
            self.spatial_prefs.spatial_intensity,
            self.reduced_motion,
        );

        let bg_alpha = (self.spatial_prefs.panel_opacity.clamp(0.55, 0.98) * 255.0) as u8;
        let fill = Color32::from_rgba_unmultiplied(8, 10, 21, bg_alpha);
        for pan in projected {
            let accent = pan.id.accent();
            let area = egui::Area::new(egui::Id::new(("leviathan-spatial-panel", pan.id)))
                .fixed_pos(pan.rect.min)
                .order(if self.spatial.active == Some(pan.id) {
                    egui::Order::Foreground
                } else {
                    egui::Order::Middle
                })
                .show(ctx, |ui| {
                    ui.set_min_size(pan.rect.size());
                    ui.set_max_size(pan.rect.size());
                    egui::Frame::NONE
                        .fill(fill)
                        .stroke(Stroke::new(
                            if self.spatial.active == Some(pan.id) { 1.45 } else { 1.05 },
                            Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), 205),
                        ))
                        .corner_radius(egui::CornerRadius::same(7))
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                let title_resp = ui
                                    .add(
                                        egui::Label::new(
                                            RichText::new(pan.id.title())
                                                .monospace()
                                                .strong()
                                                .size(11.5)
                                                .color(accent),
                                        )
                                        .sense(Sense::click_and_drag()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::Grab)
                                    .on_hover_text("Drag to reposition in 3D sanctuary space; head tracks new position");
                                if title_resp.clicked() {
                                    self.spatial.active = Some(pan.id);
                                }
                                if title_resp.dragged() {
                                    self.spatial.active = Some(pan.id);
                                    let wdelta = self.camera.unproject_drag_delta(
                                        title_resp.drag_delta(),
                                        pan.world_anchor,
                                        stage,
                                    );
                                    self.spatial.nudge_world_offset(pan.id, wdelta);
                                }
                                if title_resp.drag_stopped() {
                                    self.spatial.sync_preferences(&mut self.spatial_prefs);
                                    self.spatial_prefs.save_default();
                                }
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.small_button("×").on_hover_text("Close spatial panel").clicked() {
                                        self.spatial.close_panel(pan.id);
                                        if let Some(h) = pan.id.head_index() {
                                            if self.active_head_orbit == Some(h) {
                                                self.open_workspace(Workspace::Overview);
                                            }
                                        }
                                        self.spatial.sync_preferences(&mut self.spatial_prefs);
                                        self.spatial_prefs.save_default();
                                    }
                                    if ui
                                        .small_button(if pan.collapsed { "+" } else { "–" })
                                        .on_hover_text("Collapse / expand panel")
                                        .clicked()
                                    {
                                        if let Some(rt) = self.spatial.panels.iter_mut().find(|p| p.id == pan.id) {
                                            rt.collapsed = !rt.collapsed;
                                        }
                                    }
                                    if ui
                                        .selectable_label(
                                            pan.pinned,
                                            RichText::new(if pan.pinned { "PINNED" } else { "Pin" })
                                                .monospace()
                                                .size(9.5),
                                        )
                                        .on_hover_text("Keep holographic panel open while viewing other heads")
                                        .clicked()
                                    {
                                        if let Some(rt) = self.spatial.panels.iter_mut().find(|p| p.id == pan.id) {
                                            rt.pinned = !rt.pinned;
                                        }
                                        self.spatial.sync_preferences(&mut self.spatial_prefs);
                                        self.spatial_prefs.save_default();
                                    }
                                    if let Some(h) = pan.id.head_index() {
                                        if ui
                                            .small_button(if self.active_head_orbit == Some(h) {
                                                "Overview"
                                            } else {
                                                "Focus"
                                            })
                                            .on_hover_text("Toggle 3/4 head focus vs Sanctuary Overview")
                                            .clicked()
                                        {
                                            if self.active_head_orbit == Some(h) {
                                                self.orbit = crate::leviathan_3d_math::OrbitState::overview();
                                                self.orbit.auto_orbit = self.spatial_prefs.cinematic_orbit;
                                                self.active_head_orbit = None;
                                            } else {
                                                self.orbit = crate::leviathan_3d_math::OrbitState::for_head(
                                                    h,
                                                    self.last_head_world[h],
                                                    (stage.width() / stage.height().max(1.0)).max(0.25),
                                                );
                                                self.active_head_orbit = Some(h);
                                            }
                                        }
                                    }
                                });
                            });
                            if !pan.collapsed && self.spatial.panel_body_is_open(pan.id) {
                                ui.separator();
                                egui::ScrollArea::both()
                                    .id_salt(("spatial-scroll", pan.id))
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        self.render_spatial_panel_body(ui, pan.id);
                                    });
                            }
                        });
                });
            if area.response.hovered() || area.response.clicked() {
                if area.response.clicked() {
                    self.spatial.active = Some(pan.id);
                }
            }
            self.spatial_blocker_rects.push(pan.rect);
        }
    }

    fn body(&mut self, ui: &mut egui::Ui, rendered: Workspace) {
        if let Workspace::Head(sel) = rendered {
            ui.horizontal(|ui| {
                if ui
                    .small_button("<< Sovereign Overview (Esc)")
                    .on_hover_text("Return 3D camera & workspace to unified overview")
                    .clicked()
                {
                    self.open_workspace(Workspace::Overview);
                }
                ui.label(
                    RichText::new(format!("FOCUSED SUBSYSTEM · {}", HEADS[sel].0))
                        .monospace()
                        .small()
                        .color(HEADS[sel].2),
                );
            });
            ui.add_space(4.0);
        }
        if rendered == Workspace::Treasury {
            let events = self.treasury.show(
                ui,
                self.snapshot.as_deref(),
                self.started.elapsed().as_secs_f32(),
                !self.reduced_motion,
            );
            if events.offering_illuminated {
                self.offering_pulse_at = Some(Instant::now());
            }
            if events.emergency_suspended {
                self.pending_auto_activate = None;
                self.send_engine_ipc_command(
                    crate::engine_ipc::EngineControlCommand::EmergencySuspend {
                        reason: "Treasury workspace emergency suspension".into(),
                    },
                );
            }
            if events.open_activation {
                self.open_workspace(Workspace::Overview);
                self.target_details_height = self.target_details_height.max(460.0);
            }
            return;
        }
        if rendered == Workspace::Evolution {
            let data_dir = &self.base_data_dir;
            let events = self.evolution.show(
                ui,
                self.treasury.mode(),
                self.snapshot.as_deref(),
                self.pending_auto_activate.is_some(),
                || {
                    [
                        crate::treasury::TradingNetwork::Testnet,
                        crate::treasury::TradingNetwork::Mainnet,
                    ]
                    .iter()
                    .any(|network| {
                        let root = data_dir.join(network.slug()).join("engine");
                        let path = crate::engine_ipc::descriptor_path(
                            &root,
                            &format!("leviathan-{}", network.slug()),
                        );
                        match std::fs::metadata(path) {
                            Ok(_) => true,
                            Err(error) => error.kind() != std::io::ErrorKind::NotFound,
                        }
                    })
                },
            );
            if events.genesis_pulse {
                self.research_changed_at[6] = Some(Instant::now());
            }
            return;
        }
        if rendered == Workspace::Source
            || (rendered == Workspace::Overview && self.snapshot.is_none())
        {
            self.source_controls(ui);
        }

        if let Workspace::Head(index @ (1..=3)) = rendered {
            ui.heading(RichText::new(HEADS[index].0).color(HEADS[index].2));
            self.diagnostics.show(ui, index);
            if let Some(data) = self.snapshot.clone() {
                ui.collapsing("Recorded engine history",|ui| match index {
                    1=>signals(ui,&data,&self.filter),
                    2=>{
                        metric(ui,"Legacy learning context records",&count_text(&data,"trade_context"),HEADS[2].2);
                        ui.colored_label(AMBER,"Historical context may contain estimated outcomes. This viewer does not certify those outcomes or feed them into learning.");
                        ui.label("The authoritative ledger remains separate until complete fill, fee and funding attribution is proven.");
                        signals(ui,&data,&self.filter);
                    },
                    _=>risk(ui,&data),
                });
            }
            return;
        }

        if rendered == Workspace::Head(0) {
            ui.heading(RichText::new("HUNTER / MARKET RADAR").color(CYAN));
            self.hunter.show(ui);
            if let Some(data) = self.snapshot.clone() {
                ui.collapsing("Observed engine instruments", |ui| {
                    observed_markets(ui, &data)
                });
            }
            return;
        }
        if let Workspace::Head(index @ (5 | 6)) = rendered {
            ui.heading(RichText::new(HEADS[index].0).color(HEADS[index].2));
            self.research.show(ui, index == 6);
            return;
        }
        if rendered == Workspace::Overview {
            self.engine_ipc_panel(ui);
        }
        let Some(data) = self.snapshot.clone() else {
            if rendered == Workspace::Overview {
                ui.add_space(10.0);
                self.synapse_section(ui);
            }
            ui.add_space(6.0);
            ui.heading("Connect to your local engine history");
            ui.label(
                "Enter the path to an existing Hydra SQLite database and select Open read-only.",
            );
            ui.label("No credentials are requested. Recorded data is displayed only after a successful, consistent read.");
            ui.add_space(12.0);
            if self.source_missing
                && self.active_path == std::path::Path::new(self.database_input.trim())
            {
                ui.label("First launch? Initialize empty local history at the path above. Trading remains disabled.");
                if ui.button("Initialize empty local history").clicked() {
                    match crate::local_setup::initialize_history(&self.active_path) {
                        Ok(()) => {
                            self.source_missing = false;
                            self.error = None;
                            self.refresh();
                        }
                        Err(error) => {
                            self.error = Some(telemetry::redact_diagnostic(&format!("{error:#}")))
                        }
                    }
                }
            }
            ui.add_space(20.0);

            return;
        };
        if self.error.is_some() {
            ui.colored_label(
                AMBER,
                "Showing the last successful snapshot; this view may be stale.",
            );
        }
        match rendered {
            Workspace::Overview => {
                self.overview(ui, &data);
            }
            Workspace::Treasury | Workspace::Evolution => {}
            Workspace::Head(index) => {
                let (name, description, color) = HEADS[index];
                ui.heading(RichText::new(name).color(color));
                ui.label(description);
                ui.separator();
                match index {
                    0 => observed_markets(ui, &data),
                    1 => {
                        ui.label("Persisted strategy decisions. No current strategy activity is inferred from history.");
                        signals(ui, &data, &self.filter);
                    }
                    2 => {
                        metric(
                            ui,
                            "Legacy learning context records",
                            &count_text(&data, "trade_context"),
                            color,
                        );
                        ui.colored_label(AMBER,"Historical context may contain estimated outcomes. This viewer does not certify those outcomes or feed them into learning.");
                        ui.label("The authoritative ledger remains separate until complete fill, fee and funding attribution is proven.");
                        signals(ui, &data, &self.filter);
                    }
                    3 => risk(ui, &data),
                    4 => {
                        nexus_lifecycle_pipeline(ui, &data);
                        ui.add_space(10.0);
                        self.search(ui);
                        journal(ui, &data, &self.filter);
                        ui.add_space(16.0);
                        fills(ui, &data, &self.filter);
                    }
                    _ => {}
                }
            }
            Workspace::Positions => {
                ui.heading("Portfolio / positions");
                positions(ui, &data);
                ui.add_space(20.0);
                equity_chart(ui, &data);
            }
            Workspace::BlackBox => {
                ui.heading("Black box");
                self.search(ui);
                events(ui, &data, &self.filter);
            }
            Workspace::Source => {
                ui.heading("Read-only research surface · schema v1");
                ui.monospace(&data.database_path);
                ui.label(format!("Consistency: {}", data.consistency));
                if ui.button("Copy redacted telemetry JSON").clicked() {
                    match serde_json::to_string_pretty(data.as_ref()) {
                        Ok(json) => ui.ctx().copy_text(json),
                        Err(e) => self.error = Some(e.to_string()),
                    }
                }
                for diagnostic in &data.diagnostics {
                    ui.label(RichText::new(diagnostic).color(MUTED));
                }
                ui.separator();
                schema(ui, &data);
            }
        }
    }
    fn search(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Search this bounded view");
            ui.text_edit_singleline(&mut self.filter);
            if ui.button("Clear").clicked() {
                self.filter.clear();
            }
        });
        ui.add_space(8.0);
    }
    fn overview(&mut self, ui: &mut egui::Ui, data: &TelemetrySnapshot) {
        let states = self.head_states();
        ui.horizontal_wrapped(|ui| {
            metric(
                ui,
                "Open position rows",
                &data.positions.len().to_string(),
                EMERALD,
            );
            metric(
                ui,
                "Recent execution rows",
                &data.intents.len().to_string(),
                CYAN,
            );
            metric(
                ui,
                "Ledger fill records",
                &count_text(data, "ledger_fills"),
                HEADS[4].2,
            );
            metric(
                ui,
                "Funding records",
                &count_text(data, "ledger_funding"),
                HEADS[2].2,
            );
        });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            for (idx, (name, _, color)) in HEADS.iter().enumerate() {
                let st = states[idx];
                let col = if st.is_alert() { AMBER } else { *color };
                if ui
                    .selectable_label(
                        self.workspace == Workspace::Head(idx),
                        RichText::new(format!("{name}: {}", st.label()))
                            .monospace()
                            .size(9.5)
                            .color(col),
                    )
                    .clicked()
                {
                    self.open_workspace(Workspace::Head(idx));
                }
            }
        });

        if let Some(session) = &data.latest_session {
            ui.label(
                RichText::new(format!(
                    "Last persisted session #{} · {} · configuration={} · {}",
                    session.id,
                    session.started_at,
                    if session.configured_live {
                        "LIVE"
                    } else {
                        "DRY RUN"
                    },
                    if session.ended_at.is_some() {
                        "ended"
                    } else {
                        "end not recorded"
                    }
                ))
                .color(MUTED),
            );
            ui.label(
                RichText::new("This historical session flag is not current live authorization.")
                    .small()
                    .color(AMBER),
            );
        }
        ui.add_space(8.0);
        ui.add_space(12.0);
        self.synapse_section(ui);
        ui.add_space(12.0);
        equity_chart(ui, data);
        ui.add_space(12.0);
        ui.heading("Latest persisted decisions");
        signals(ui, data, "");
    }

    fn switch_network(&mut self, net: crate::treasury::TradingNetwork) {
        if self.selected_network == net && self.treasury.active_network() == net {
            return;
        }
        self.engine_ipc_network_generation = self.engine_ipc_network_generation.wrapping_add(1);
        if let Some(research) = &self.auto_research_rx {
            research.cancel.store(true, Ordering::SeqCst);
        }
        self.selected_network = net;
        self.treasury.set_network(net);
        self.engine_ipc_root = self.base_data_dir.join(net.slug()).join("engine");
        self.engine_ipc_id = format!("leviathan-{}", net.slug());
        let net_db = self
            .engine_ipc_root
            .join(format!("hydra_{}.db", net.slug()));
        self.active_path = net_db.clone();
        self.snapshot = None;
        self.snapshot_fingerprints = None;
        self.source_missing = false;
        self.last_received = None;
        self.error = None;
        self.database_input = net_db.display().to_string();
        if let Ok(mut g) = self.host_targets.lock() {
            *g = (self.engine_ipc_root.clone(), net_db);
        }
        self.engine_ipc_state = None;
        self.engine_ipc_poll_in_flight = false;
        self.pending_auto_activate = None;
        self.next_preparation_cycle = None;
        self.pending_preparation_research = None;
        self.next_paper_preparation_cycle = None;
        self.pilot_approved_scope = None;
        self.boundaries_proposed_for_wallet = None;
        self.last_research_outcome = None;
        self.engine_ipc_notice = Some(format!(
            "Switched network to {} (isolated vault, endpoint, IPC root & database).",
            net.label()
        ));
        self.refresh();
    }

    fn apply_proposed_limits(&mut self, lim: &crate::live_gate::MonitoredPilotLimits) {
        self.pilot_max_capital_usd = lim.max_allocated_capital_usd.normalize().to_string();
        self.pilot_max_order_usd = lim.max_order_notional_usd.normalize().to_string();
        self.pilot_max_pos_usd = lim
            .max_position_notional_usd
            .unwrap_or(lim.max_order_notional_usd)
            .normalize()
            .to_string();
        self.pilot_max_agg_usd = lim.max_aggregate_exposure_usd.normalize().to_string();
        self.pilot_max_positions = lim.max_concurrent_positions;
        self.pilot_max_leverage = lim.max_leverage.normalize().to_string();
        self.pilot_max_daily_loss_usd = lim.max_daily_loss_usd.normalize().to_string();
        self.pilot_max_session_loss_usd = lim.max_session_loss_usd.normalize().to_string();
        self.pilot_max_drawdown_ratio = lim.max_drawdown_ratio.normalize().to_string();
        self.pilot_duration_mins = (lim.pilot_session_duration_secs / 60).clamp(5, 240);
        self.pilot_lease_mins = (lim.operator_supervision_lease_secs / 60).clamp(2, 60);
        self.pilot_symbols_csv = lim
            .allowed_instruments
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(",");
        self.pilot_strategy_id_input = lim.qualified_strategy_id.clone();
    }

    fn maybe_auto_propose_limits(&mut self, force: bool) {
        let Some(profile) = self.treasury.profile() else {
            return;
        };
        let Some(discovery) = self.treasury.wallet_discovery() else {
            return;
        };
        let verification = &discovery.verification;
        if discovery.network != self.selected_network
            || verification.dedicated_wallet_address != profile.dedicated_wallet_address
            || verification.derived_signer_address != profile.derived_signer_address
        {
            return;
        }
        let available_capital = verification
            .account_equity_usd
            .min(verification.withdrawable_collateral_usd);
        if !force {
            if self.strategy_scope_in_use() {
                return;
            }
            if let Some(previous) = self
                .boundaries_proposed_for_wallet
                .as_ref()
                .filter(|previous| previous.wallet == profile.dedicated_wallet_address)
            {
                if previous.discovery_at == verification.verified_at {
                    return;
                }
                let owner_edited = match previous.applied_limits.as_ref() {
                    Some(applied) => self.build_owner_pilot_limits().as_ref() != Ok(applied),
                    None => !self.pilot_symbols_csv.trim().is_empty(),
                };
                if owner_edited {
                    return;
                }
            }
        }
        let proposal = discovery.suggested_pilot_limits(&self.pilot_strategy_id_input);
        let wallet = profile.dedicated_wallet_address.clone();
        let discovery_at = verification.verified_at.clone();
        self.pilot_approved_scope = None;
        let hold = match proposal {
            Ok(proposal) => {
                self.apply_proposed_limits(&proposal);
                None
            }
            Err(error) => {
                self.pilot_symbols_csv.clear();
                Some(error.to_string())
            }
        };
        self.boundaries_proposed_for_wallet = Some(BoundaryProposal {
            wallet,
            discovery_at,
            applied_limits: self.build_owner_pilot_limits().ok(),
            hold,
        });
        if self.pilot_symbols_csv.is_empty() {
            return;
        }
        self.engine_ipc_notice = Some(format!(
            "Suggested {} limits from ${:.2} available capital and markets that fit at discovery prices.",
            self.selected_network.label(), available_capital
        ));
    }

    fn verified_wallet_scope(&self) -> Option<VerifiedWalletScope> {
        if !self.treasury.is_wallet_configured() || !self.treasury.is_venue_verified() {
            return None;
        }
        let profile = self.treasury.profile()?;
        Some(VerifiedWalletScope {
            wallet: profile.dedicated_wallet_address.clone(),
            signer: profile.derived_signer_address.clone(),
            available_capital: self.treasury.discovered_available_capital_usd()?,
        })
    }

    fn wallet_scope_is_current(&self, scope: &VerifiedWalletScope) -> bool {
        self.treasury.is_wallet_configured()
            && self.treasury.is_venue_verified()
            && self.treasury.profile().is_some_and(|profile| {
                profile.dedicated_wallet_address == scope.wallet
                    && profile.derived_signer_address == scope.signer
            })
            && self.treasury.discovered_available_capital_usd() == Some(scope.available_capital)
    }

    fn start_autonomous_research(&mut self, ctx: &egui::Context, reuse_saved: bool, shadow: bool) {
        if self.auto_research_rx.is_some() || self.supervised_session_active() {
            return;
        }
        let net = self.selected_network;
        let syms: Vec<String> = self
            .pilot_symbols_csv
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        if self.treasury.is_wallet_configured() && syms.is_empty() {
            self.engine_ipc_notice = Some(
                "Wallet-scoped research is waiting for an eligible market. Review the proposed session boundaries."
                    .into(),
            );
            return;
        }
        let wallet_scope = self.verified_wallet_scope();
        if self.treasury.is_wallet_configured() && wallet_scope.is_none() {
            self.engine_ipc_notice =
                Some("Verify wallet collateral before starting wallet-scoped research.".into());
            return;
        }
        let available_capital = wallet_scope.as_ref().map(|scope| scope.available_capital);
        let out_dir = self.base_data_dir.join(net.slug()).join("research");
        let handle = self.task_registry.register(
            "auto-research",
            crate::autonomy::TaskKind::AutonomousResearch,
            format!("{} multi-family research", net.label()),
        );
        let cancel = handle.cancel_flag.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.auto_research_rx = Some(ResearchJob {
            generation: self.engine_ipc_network_generation,
            wallet_scope,
            cancel: cancel.clone(),
            receiver: rx,
        });
        let ctx = ctx.clone();
        let task_on_spawn_error = handle.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("hydra-auto-research".into())
            .spawn(move || {
                let trust = crate::trusted_evidence::TrustStore::open_default().ok();
                if let Some((path, digest)) = trust
                    .as_ref()
                    .filter(|_| {
                        net.is_mainnet() && reuse_saved && !shadow && available_capital.is_none()
                    })
                    .and_then(|trust| {
                        crate::autonomy::find_qualified_mainnet_strategy(&out_dir, trust, &cancel)
                    })
                {
                    let result = load_verified_research_config(&path, &digest)
                        .map(|config| ResearchJobResult::RestoredMainnet {
                            path,
                            digest,
                            config,
                        })
                        .map_err(|error| {
                            crate::telemetry::redact_diagnostic(&format!("{error:#}"))
                        });
                    let message = result.as_ref().map_or_else(String::as_str, |_| {
                        "Recovered current qualified Mainnet strategy."
                    });
                    handle.finish(result.is_ok(), message);
                    let _ = tx.send(result);
                    ctx.request_repaint();
                    return;
                }
                let res = crate::autonomy::run_research_with_capital(
                    net,
                    &syms,
                    &out_dir,
                    trust.as_ref(),
                    &cancel,
                    Some(&handle),
                    available_capital,
                );
                let res = res.and_then(|outcome| {
                    let proposed_config =
                        if !shadow && (net.is_testnet() || outcome.qualified_for_mainnet) {
                            Some(load_verified_research_config(
                                &outcome.strategy_artifact_path,
                                &outcome.recommended_config_sha3,
                            )?)
                        } else {
                            None
                        };
                    Ok(ResearchJobResult::Evaluated {
                        outcome: Box::new(outcome),
                        proposed_config,
                    })
                });
                let out = match res {
                    Ok(result) => Ok(result),
                    Err(e) => {
                        let msg = crate::telemetry::redact_diagnostic(&format!("{e:#}"));
                        handle.finish(false, msg.clone());
                        Err(msg)
                    }
                };
                let _ = tx.send(out);
                ctx.request_repaint();
            })
        {
            self.auto_research_rx = None;
            let message = format!("Could not start autonomous research: {error}");
            task_on_spawn_error.finish(false, message.clone());
            self.engine_ipc_notice = Some(message);
        }
    }

    fn start_auto_public_paper(&mut self, ctx: &egui::Context) {
        if self.auto_public_paper_rx.is_some() {
            return;
        }
        let handle = self.task_registry.register(
            "auto-public-paper",
            crate::autonomy::TaskKind::PublicPaperQualification,
            "Collecting public-market paper lifecycle evidence",
        );
        let cfg_sha = self.treasury.selected_strategy_config_sha3();
        let root = self
            .base_data_dir
            .join("mainnet")
            .join("public-paper-qualification");
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        let task_on_spawn_error = handle.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("hydra-auto-public-paper".into())
            .spawn(move || {
                let result = (|| -> anyhow::Result<String> {
                    let trust = crate::trusted_evidence::TrustStore::open_default()?;
                    std::fs::create_dir_all(&root)?;
                    let store = crate::paper_store::PaperStore::open(root.join("qualification.db"))?;
                    let session = store.create_session(
                        crate::paper_store::PaperSessionKind::PublicPaper,
                        "Mainnet preparation (simulation)",
                        crate::paper_pipeline::SynapsePipelineConfig::default(),
                    )?;
                    let runtime = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let proof = runtime.block_on(crate::paper_service::run_paper_session_service(
                        crate::paper_service::PaperServiceConfig {
                            root,
                            store,
                            session_id: session.session_id,
                            ws_url: crate::hunter_stream::HYPERLIQUID_PUBLIC_WS_URL.into(),
                            info_url: crate::hunter::HYPERLIQUID_PUBLIC_INFO_URL.into(),
                            tick_interval_s: 5,
                            max_ticks: Some(12),
                        },
                        handle.cancel_flag.clone(),
                    ))?;
                    anyhow::ensure!(!handle.is_cancelled(), "Public paper preparation canceled");
                    anyhow::ensure!(
                        proof.cycle_count >= 3,
                        "Public paper completed {} cycles. At least three are required.",
                        proof.cycle_count
                    );
                    let binding = crate::trusted_evidence::DeploymentBinding::current(&cfg_sha);
                    let paper = trust.latest_valid_matching(
                        crate::trusted_evidence::TrustedEvidenceKind::PublicPaperLifecycle,
                        &binding,
                        chrono::Utc::now().timestamp_millis(),
                        Some(&proof.session_id),
                    );
                    anyhow::ensure!(
                        paper.satisfied,
                        "Public paper stopped, but TrustStore did not verify its lifecycle evidence: {}",
                        paper.reason
                    );
                    Ok(format!("Public paper evidence verified after {} cycles.", proof.cycle_count))
                })()
                .map_err(|error| crate::telemetry::redact_diagnostic(&format!("{error:#}")));
                handle.finish(result.is_ok(), match &result {
                    Ok(message) | Err(message) => message.clone(),
                });
                let _ = tx.send(result);
                ctx.request_repaint();
            })
        {
            let message = format!("Could not start public paper preparation: {error}");
            task_on_spawn_error.finish(false, message.clone());
            self.auto_public_paper_note = Some(message);
            return;
        }
        self.auto_public_paper_rx = Some(rx);
        self.auto_public_paper_note = None;
    }

    fn start_auto_testnet_proof(&mut self, ctx: &egui::Context) {
        if self.auto_testnet_proof_rx.is_some() {
            return;
        }
        if !self.selected_network.is_testnet() || !self.treasury_ready_for_activation() {
            self.auto_testnet_proof_note = Some(
                "Verify and authorize the dedicated Testnet wallet before running proof.".into(),
            );
            return;
        }
        let Some(wallet) = self.verified_wallet_scope() else {
            return;
        };
        let work_root = self.base_data_dir.join("testnet").join("qualify_probe");
        let notional = match crate::testnet_qualify::parse_proof_budget(&self.pilot_max_order_usd) {
            Ok(notional) => notional,
            Err(error) => {
                self.auto_testnet_proof_note = Some(error.to_string());
                return;
            }
        };
        let handle = self.task_registry.register(
            "auto-testnet-proof",
            crate::autonomy::TaskKind::TestnetQualification,
            "Isolated Testnet functional verification",
        );
        let cancel = handle.cancel_flag.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        let ctx = ctx.clone();
        let task_on_spawn_error = handle.clone();
        if let Err(error) = std::thread::Builder::new()
            .name("hydra-auto-testnet-proof".into())
            .spawn(move || {
                let res = (|| -> anyhow::Result<String> {
                    let tstore = crate::treasury::TreasuryStore::default_testnet_store()?;
                    let trust = crate::trusted_evidence::TrustStore::open_default()?;
                    let rep = crate::autonomy::run_auto_testnet_qualification_for_wallet(
                        &tstore,
                        &trust,
                        &work_root,
                        notional,
                        &cancel,
                        Some(&handle),
                        Some((&wallet.wallet, &wallet.signer)),
                    )?;
                    Ok(format!(
                        "Testnet proof passed={} ({}, equity=${:.2}, stop verified={}, position flat={}, no resting orders={}, settlement={})",
                        rep.scenario_passed,
                        rep.symbol,
                        rep.equity_usd,
                        rep.stop_readback_verified,
                        rep.zero_residual_exposure,
                        rep.zero_residual_orders,
                        rep.verified_net_settlement_usdc
                            .map(|net| format!("verified net {net} USDC"))
                            .or(rep.settlement_hold_reason)
                            .unwrap_or_else(|| "unverified".into())
                    ))
                })()
                .map_err(|e| {
                    let msg = crate::telemetry::redact_diagnostic(&format!("{e:#}"));
                    handle.finish(false, msg.clone());
                    msg
                });
                let _ = tx.send(res);
                ctx.request_repaint();
            })
        {
            let message = format!("Could not start Testnet proof: {error}");
            task_on_spawn_error.finish(false, message.clone());
            self.auto_testnet_proof_note = Some(message);
            return;
        }
        self.auto_testnet_proof_rx = Some(rx);
        self.auto_testnet_proof_note = None;
    }

    fn send_activation_command(
        &mut self,
        net: crate::treasury::TradingNetwork,
        limits: crate::live_gate::MonitoredPilotLimits,
        consent: String,
        cfg_sha: String,
        risk_sha: String,
    ) {
        let cmd = if net.is_testnet() {
            crate::engine_ipc::EngineControlCommand::ActivateAutonomousTestnet {
                limits,
                owner_consent_statement: consent,
                expected_strategy_config_sha3: cfg_sha,
                expected_risk_policy_sha3: risk_sha,
            }
        } else {
            crate::engine_ipc::EngineControlCommand::ActivateRestrictedPilot {
                limits,
                owner_consent_statement: consent,
                expected_strategy_config_sha3: cfg_sha,
                expected_risk_policy_sha3: risk_sha,
            }
        };
        self.send_engine_ipc_command(cmd);
    }

    fn recheck_paper_after_strategy_change(&mut self, previous_digest: &str, now: Instant) {
        if self.selected_network.is_mainnet()
            && self.next_paper_preparation_cycle.is_some()
            && self.treasury.selected_strategy_config_sha3() != previous_digest
        {
            self.next_paper_preparation_cycle = Some(now);
        }
    }

    fn poll_autonomy_jobs(&mut self, frame_start: Instant, ui: &mut egui::Ui) {
        if self.selected_network != self.treasury.active_network() {
            self.switch_network(self.treasury.active_network());
        }
        if let Some(job) = self.auto_research_rx.as_ref() {
            if self.supervised_session_active() {
                job.cancel.store(true, Ordering::SeqCst);
            }
            let current_scope = job.generation == self.engine_ipc_network_generation
                && !job.cancel.load(Ordering::SeqCst);
            let res = match job.receiver.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                    "Research worker stopped before reporting a result.".into(),
                )),
            };
            if let Some(res) = res {
                let current_wallet_scope = job.wallet_scope.is_some()
                    == self.treasury.is_wallet_configured()
                    && job.wallet_scope == self.verified_wallet_scope();
                self.auto_research_rx = None;
                match res {
                    _ if !current_scope => {}
                    _ if !current_wallet_scope => {
                        self.engine_ipc_notice = Some("Wallet, signer or available collateral changed during research. The result was not applied.".into());
                        if self.next_preparation_cycle.is_some() {
                            self.next_preparation_cycle = Some(frame_start);
                        }
                    }
                    Ok(ResearchJobResult::Evaluated {
                        outcome: out,
                        proposed_config,
                    }) if out.network == self.selected_network => {
                        if let Some(config) =
                            proposed_config.filter(|_| !self.strategy_scope_in_use())
                        {
                            let previous_digest = self.treasury.selected_strategy_config_sha3();
                            self.treasury.set_selected_strategy_artifact(
                                &out.strategy_artifact_path,
                                *config,
                                out.recommended_config_sha3.clone(),
                            );
                            self.recheck_paper_after_strategy_change(&previous_digest, frame_start);
                            self.pilot_approved_scope = None;
                        }
                        self.treasury.invalidate_trusted_cache();
                        self.engine_ipc_notice = Some(out.explanation.clone());
                        self.last_research_outcome = Some(*out);
                    }
                    Ok(ResearchJobResult::Evaluated { outcome: out, .. }) => {
                        self.engine_ipc_notice = Some(format!(
                            "{} research finished. Its result was not applied to this network.",
                            out.network.label()
                        ));
                    }
                    Ok(ResearchJobResult::RestoredMainnet {
                        path,
                        digest,
                        config,
                    }) => {
                        if self.selected_network.is_mainnet() && !self.strategy_scope_in_use() {
                            let previous_digest = self.treasury.selected_strategy_config_sha3();
                            self.treasury
                                .set_selected_strategy_artifact(&path, *config, digest);
                            self.recheck_paper_after_strategy_change(&previous_digest, frame_start);
                            self.treasury.invalidate_trusted_cache();
                            self.pilot_approved_scope = None;
                            self.last_research_outcome = None;
                            self.engine_ipc_notice = Some("Recovered a saved Mainnet strategy with current qualification evidence.".into());
                        }
                    }
                    Err(e) => {
                        self.engine_ipc_notice = Some(format!("Autonomous research stopped: {e}"));
                    }
                }
            }
        }
        if let Some(rx) = self.auto_public_paper_rx.as_ref() {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                    "Public paper worker stopped before reporting a result.".into(),
                )),
            };
            if let Some(result) = result {
                self.auto_public_paper_rx = None;
                self.treasury.invalidate_trusted_cache();
                self.auto_public_paper_note = Some(match result {
                    Ok(message) | Err(message) => message,
                });
            }
        }
        if let Some(rx) = self.auto_testnet_proof_rx.as_ref() {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    let message = "The Testnet proof worker stopped before reporting a result. Check the Testnet wallet for open positions and protective orders before retrying.";
                    self.task_registry.complete(
                        "auto-testnet-proof",
                        crate::autonomy::TaskStatus::Failed,
                        message,
                    );
                    Some(Err(message.into()))
                }
            };
            if let Some(result) = result {
                self.auto_testnet_proof_rx = None;
                self.treasury.invalidate_trusted_cache();
                let message = match result {
                    Ok(message) => message,
                    Err(error) => format!("Testnet proof failed: {error}"),
                };
                if self.selected_network.is_testnet() {
                    self.engine_ipc_notice = Some(message.clone());
                }
                self.auto_testnet_proof_note = Some(message);
            }
        }
        while let Ok(host_snap) = self.host_res_rx.try_recv() {
            self.cached_host_resources = Some(host_snap);
        }
        self.poll_preparation_schedule(frame_start, ui.ctx());
        if self.last_performance_sample.is_some_and(|last| {
            frame_start.saturating_duration_since(last) < Duration::from_millis(250)
        }) {
            return;
        }
        self.last_performance_sample = Some(frame_start);
        self.displayed_frame_summary = self.frame_stats.summary();
        let ui_ms = self
            .displayed_frame_summary
            .as_ref()
            .map_or(16.0, |s| s.ui_build_p95_ms);
        let eng_tick_ms = self
            .engine_ipc_state
            .as_ref()
            .map_or(0, |s| s.tick_latency_ms);
        self.last_resource_snap = Some(self.resource_monitor.sample_with_host(
            self.cached_host_resources.as_ref(),
            ui_ms,
            eng_tick_ms,
        ));
        if let Some(ref st) = self.engine_ipc_state {
            self.task_registry.upsert_external(
                "engine-worker",
                crate::autonomy::TaskKind::EngineWorker,
                if st.controlled_close_requested || st.mode == "CLOSING" {
                    crate::autonomy::TaskStatus::Cancelling
                } else {
                    crate::autonomy::TaskStatus::Running
                },
                100,
                format!(
                    "{} mode={} ticks={}",
                    st.network.to_uppercase(),
                    st.mode,
                    st.engine_ticks
                ),
            );
            if let Some(spid) = st.supervisor_pid {
                self.task_registry.upsert_external(
                    "engine-supervisor",
                    crate::autonomy::TaskKind::EngineSupervisor,
                    if st.supervisor_alive {
                        crate::autonomy::TaskStatus::Running
                    } else {
                        crate::autonomy::TaskStatus::Failed
                    },
                    100,
                    format!("PID {spid} alive={}", st.supervisor_alive),
                );
            }
        }
        let _ = (frame_start, ui);
    }

    fn treasury_ready_for_activation(&self) -> bool {
        self.treasury.is_wallet_configured()
            && !self.treasury.verifying()
            && self.treasury.verification_error().is_none()
            && self.treasury.is_venue_verified()
            && self
                .treasury
                .profile()
                .is_some_and(|profile| profile.wallet_authorized && profile.risk_acknowledged)
            && !self.treasury.is_suspended()
    }

    fn supervised_session_active(&self) -> bool {
        self.engine_ipc_state
            .as_ref()
            .is_some_and(|state| state.pilot_active)
    }

    fn strategy_scope_in_use(&self) -> bool {
        self.pilot_approved_scope.is_some()
            || self.pending_auto_activate.is_some()
            || self
                .engine_ipc_state
                .as_ref()
                .is_some_and(|state| state.pilot_active || !state.account_masked.is_empty())
    }

    fn poll_preparation_schedule(&mut self, now: Instant, ctx: &egui::Context) {
        if self.treasury.is_suspended() {
            self.next_preparation_cycle = None;
            self.pending_preparation_research = None;
            self.next_paper_preparation_cycle = None;
            return;
        }
        if self
            .last_resource_snap
            .as_ref()
            .is_some_and(|snapshot| snapshot.throttle.pause_background_research)
        {
            return;
        }
        self.poll_scheduled_research(now, ctx);

        if !self.selected_network.is_mainnet()
            || self
                .next_paper_preparation_cycle
                .is_none_or(|due| now < due)
            || self.auto_public_paper_rx.is_some()
        {
            return;
        }
        let readiness = self.treasury.cached_trusted_readiness(ctx);
        if let Some(status) = readiness.statuses.iter().find(|status| {
            status.kind == crate::trusted_evidence::TrustedEvidenceKind::PublicPaperLifecycle
        }) {
            self.next_paper_preparation_cycle = Some(now + PREPARATION_INTERVAL);
            if !status.satisfied {
                self.start_auto_public_paper(ctx);
            }
        } else {
            // TrustStore reads complete in a background worker.
            self.next_paper_preparation_cycle = Some(now + PAPER_READINESS_RECHECK);
        }
    }

    fn poll_scheduled_research(&mut self, now: Instant, ctx: &egui::Context) {
        if self.next_preparation_cycle.is_none_or(|due| now < due)
            || self.auto_research_rx.is_some()
        {
            return;
        }
        let scope_in_use = self.strategy_scope_in_use();
        if self.pending_preparation_research.is_none()
            && !scope_in_use
            && self.treasury.is_wallet_configured()
        {
            self.pending_preparation_research = Some(PreparationResearch::RecurringPreparation);
            self.treasury.trigger_active_wallet_discovery(ctx);
            return;
        }
        let discovery_status = self.pending_preparation_research.map_or(
            ResearchDiscoveryStatus::Ready { reuse_saved: false },
            |waiting| {
                waiting.status(
                    self.treasury.verifying(),
                    self.treasury.verification_error().is_some(),
                    self.treasury.is_venue_verified(),
                )
            },
        );
        if discovery_status == ResearchDiscoveryStatus::Waiting {
            return;
        }
        self.pending_preparation_research = None;
        self.next_preparation_cycle = Some(now + PREPARATION_INTERVAL);
        let ResearchDiscoveryStatus::Ready { reuse_saved } = discovery_status else {
            return;
        };
        if !self
            .engine_ipc_state
            .as_ref()
            .is_some_and(|state| state.pilot_active)
        {
            self.start_autonomous_research(ctx, reuse_saved, scope_in_use);
        }
    }

    fn drain_engine_ipc_responses(&mut self) {
        while let Ok(msg) = self.engine_ipc_rx.try_recv() {
            // A response from a prior selection must not replace current readiness,
            // even if the operator switched away and back to the same network.
            if msg.network_generation != self.engine_ipc_network_generation {
                continue;
            }
            if msg.is_poll {
                self.engine_ipc_poll_in_flight = false;
                match msg.result {
                    Ok(resp) => {
                        let sup_ready = resp.supervisor_pid.is_some() && resp.supervisor_alive;
                        if resp.ok && sup_ready {
                            if let Some(pending) = &mut self.pending_auto_activate {
                                let observed_pid = pending.worker_pid.get_or_insert(resp.pid);
                                if *observed_pid != resp.pid {
                                    self.pending_auto_activate = None;
                                    self.pilot_approved_scope = None;
                                    self.engine_ipc_notice = Some(
                                        "The worker was replaced during startup. Review and approve the session again.".into(),
                                    );
                                }
                            }
                        }
                        let activation_hold =
                            worker_activation_hold(&resp, chrono::Utc::now().timestamp_millis());
                        let recovery_pending =
                            activation_hold.is_some() && startup_hold_can_clear(&resp);
                        let deployed_strategy = resp.deployed_strategy_config_sha3.clone();
                        let deployed_risk = resp.deployed_risk_policy_sha3.clone();
                        self.engine_ipc_state = Some(resp);
                        if sup_ready && !recovery_pending && !self.treasury.verifying() {
                            if let Some(PendingActivation {
                                network: net,
                                approval:
                                    ApprovedPilotScope {
                                        limits,
                                        consent,
                                        expected_strategy,
                                        expected_risk,
                                        wallet,
                                    },
                                ..
                            }) = self.pending_auto_activate.take()
                            {
                                if activation_hold.is_none()
                                    && self.wallet_scope_is_current(&wallet)
                                    && net == self.selected_network
                                    && self.treasury_ready_for_activation()
                                    && self
                                        .build_owner_pilot_limits()
                                        .is_ok_and(|current| current == limits)
                                    && self.treasury.selected_strategy_config_sha3()
                                        == expected_strategy
                                    && deployed_strategy == expected_strategy
                                    && deployed_risk == expected_risk
                                {
                                    self.send_activation_command(
                                        net,
                                        limits,
                                        consent,
                                        expected_strategy,
                                        expected_risk,
                                    );
                                } else {
                                    self.engine_ipc_notice = Some(activation_hold.unwrap_or(
                                        "The session scope changed during startup. Review and approve it again."
                                    ).into());
                                }
                            }
                        }
                    }
                    Err(_) => {
                        self.engine_ipc_state = None;
                    }
                }
            } else {
                match msg.result {
                    Ok(resp) => {
                        self.engine_ipc_notice = Some(format!(
                            "[IPC ok={}] mode={} susp={} :: {}",
                            resp.ok, resp.mode, resp.emergency_suspended, resp.message
                        ));
                        self.engine_ipc_state = Some(resp);
                    }
                    Err(e) => {
                        self.engine_ipc_notice = Some(format!("Engine IPC error: {e}"));
                    }
                }
            }
        }
    }

    fn poll_engine_ipc(&mut self, now: Instant, force: bool) {
        if self
            .pending_auto_activate
            .as_ref()
            .is_some_and(|pending| now >= pending.deadline)
        {
            self.pending_auto_activate = None;
            self.engine_ipc_notice = Some("The supervised worker did not become ready within 90 seconds. Check the worker and review the session limits before retrying.".into());
        }
        self.drain_engine_ipc_responses();
        if !force
            && self
                .last_engine_ipc_poll
                .is_some_and(|t| now.duration_since(t) < Duration::from_secs(2))
        {
            return;
        }
        if self.engine_ipc_poll_in_flight {
            return;
        }
        self.last_engine_ipc_poll = Some(now);
        // The IPC worker already reads the descriptor before opening a
        // connection. Avoid a synchronous filesystem probe on the paint path.
        self.engine_ipc_nonce = crate::engine_ipc::EngineIpcClient::next_nonce();
        let req = EngineIpcTaskReq {
            network_generation: self.engine_ipc_network_generation,
            is_poll: true,
            root: self.engine_ipc_root.clone(),
            id: self.engine_ipc_id.clone(),
            nonce: self.engine_ipc_nonce,
            cmd: crate::engine_ipc::EngineControlCommand::GetState,
            expected_worker_pid: None,
        };
        if self.engine_ipc_tx.try_send(req).is_ok() {
            self.engine_ipc_poll_in_flight = true;
        }
    }

    fn send_engine_ipc_command(&mut self, cmd: crate::engine_ipc::EngineControlCommand) {
        use crate::engine_ipc::EngineControlCommand;
        let expected_worker_pid = if matches!(
            &cmd,
            EngineControlCommand::ActivateAutonomousTestnet { .. }
                | EngineControlCommand::ActivateRestrictedPilot { .. }
        ) {
            let Some(state) = self.engine_ipc_state.as_ref() else {
                self.engine_ipc_notice = Some(
                    "No supervised worker is available. Review and approve the session again once connected.".into(),
                );
                return;
            };
            Some(state.pid)
        } else {
            None
        };
        let desc = crate::engine_ipc::descriptor_path(&self.engine_ipc_root, &self.engine_ipc_id);
        if !desc.is_file() {
            self.engine_ipc_state = None;
            self.engine_ipc_notice = Some(format!(
                "No active headless engine IPC descriptor at {}",
                desc.display()
            ));
            return;
        }
        self.engine_ipc_nonce = crate::engine_ipc::EngineIpcClient::next_nonce();
        let req = EngineIpcTaskReq {
            network_generation: self.engine_ipc_network_generation,
            is_poll: false,
            root: self.engine_ipc_root.clone(),
            id: self.engine_ipc_id.clone(),
            nonce: self.engine_ipc_nonce,
            cmd,
            expected_worker_pid,
        };
        match self.engine_ipc_tx.try_send(req) {
            Ok(()) => {
                self.engine_ipc_notice = Some("Dispatched engine IPC command…".into());
            }
            Err(_) => {
                self.engine_ipc_notice =
                    Some("Engine IPC command queue busy; retry shortly.".into());
            }
        }
    }

    fn spawn_supervised_engine_worker(&mut self, pilot_capable: bool) {
        let exe = match std::env::current_exe() {
            Ok(p) => p,
            Err(e) => {
                if pilot_capable {
                    self.pending_auto_activate = None;
                }
                self.engine_ipc_notice = Some(format!("locate executable failed: {e}"));
                return;
            }
        };
        let is_cli = exe
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|n| n.eq_ignore_ascii_case("hydra"));
        let db_path = self.active_path.clone();
        if let Some(parent) = db_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let mut cmd = std::process::Command::new(&exe);
        if is_cli {
            cmd.arg("--no-banner")
                .arg("watchdog-supervise")
                .arg("--target")
                .arg("engine")
                .arg("--max-launches")
                .arg("4");
        } else {
            cmd.arg("--watchdog-supervisor")
                .arg("--watchdog-target")
                .arg("engine")
                .arg("--watchdog-max-launches")
                .arg("4");
        }
        cmd.arg("--network")
            .arg(self.selected_network.slug())
            .arg("--root")
            .arg(&self.engine_ipc_root)
            .arg("--db")
            .arg(&db_path)
            .arg("--engine-id")
            .arg(&self.engine_ipc_id);
        let syms = self.pilot_symbols_csv.trim();
        if !syms.is_empty() {
            cmd.arg("--symbols").arg(syms);
        }
        if let Some(cfg_path) = self.treasury.selected_strategy_config_path() {
            cmd.arg("--strategy-config").arg(cfg_path);
        }
        if pilot_capable {
            cmd.arg("--pilot-capable");
        }
        cmd.stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            const DETACHED_PROCESS: u32 = 0x0000_0008;
            cmd.creation_flags(CREATE_NO_WINDOW | DETACHED_PROCESS);
        }
        match cmd.spawn() {
            Ok(child) => {
                self.task_registry.upsert_external(
                    "engine-supervisor",
                    crate::autonomy::TaskKind::EngineSupervisor,
                    crate::autonomy::TaskStatus::Running,
                    100,
                    format!(
                        "{} supervisor PID {} (pilot_capable={pilot_capable})",
                        self.selected_network.label(),
                        child.id()
                    ),
                );
                self.engine_ipc_notice = Some(format!(
                    "Started supervised {} engine worker (watchdog pid={}, mode=OBSERVATION, pilot_capable={})",
                    self.selected_network.label(),
                    child.id(),
                    pilot_capable
                ));
            }
            Err(e) => {
                if pilot_capable {
                    self.pending_auto_activate = None;
                }
                self.engine_ipc_notice = Some(format!("Spawn engine worker failed: {e}"));
            }
        }
    }

    fn build_owner_pilot_limits(&self) -> Result<crate::live_gate::MonitoredPilotLimits, String> {
        use std::str::FromStr;
        let dec = |label: &str, s: &str| {
            rust_decimal::Decimal::from_str(s.trim())
                .map_err(|_| format!("Invalid decimal for {label}: '{s}'"))
        };
        let wallet_address = self
            .treasury
            .profile()
            .map(|p| p.dedicated_wallet_address.clone())
            .unwrap_or_default();
        let allowed_instruments: std::collections::BTreeSet<String> = self
            .pilot_symbols_csv
            .split(',')
            .map(|s| s.trim().to_ascii_uppercase())
            .filter(|s| !s.is_empty())
            .collect();
        let max_allocated_capital_usd = dec("max capital USD", &self.pilot_max_capital_usd)?;
        let max_order_notional_usd = dec("max order USD", &self.pilot_max_order_usd)?;
        let max_position_notional_usd = Some(dec("max position USD", &self.pilot_max_pos_usd)?);
        let max_aggregate_exposure_usd = dec("max exposure USD", &self.pilot_max_agg_usd)?;
        let max_leverage = dec("max leverage", &self.pilot_max_leverage)?;
        let max_daily_loss_usd = dec("max daily loss USD", &self.pilot_max_daily_loss_usd)?;
        let max_session_loss_usd = dec("max session loss USD", &self.pilot_max_session_loss_usd)?;
        let max_drawdown_ratio = dec("max drawdown ratio", &self.pilot_max_drawdown_ratio)?;
        let strategy_id = self
            .treasury
            .preferred_pilot_strategy(self.pilot_strategy_id_input.trim())
            .ok_or("The selected configuration has no executable strategy.")?;
        let limits = crate::live_gate::MonitoredPilotLimits {
            wallet_address,
            allowed_instruments,
            qualified_strategy_id: strategy_id.to_string(),
            strategy_registry_version: crate::fang_engine::REGISTRY_VERSION.to_string(),
            max_allocated_capital_usd,
            max_order_notional_usd,
            max_position_notional_usd,
            max_aggregate_exposure_usd,
            max_concurrent_positions: self.pilot_max_positions.max(1),
            max_leverage,
            max_daily_loss_usd,
            max_session_loss_usd,
            max_drawdown_ratio,
            permitted_order_types: std::collections::BTreeSet::from([
                crate::live_gate::PilotOrderType::LimitPostOnly,
                crate::live_gate::PilotOrderType::LimitIoc,
                crate::live_gate::PilotOrderType::NativeReduceOnlyStop,
            ]),
            pilot_session_duration_secs: self.pilot_duration_mins.clamp(5, 240) * 60,
            operator_supervision_lease_secs: self.pilot_lease_mins.clamp(2, 60) * 60,
        };
        limits.validate().map_err(|e| format!("{e:#}"))?;
        Ok(limits)
    }

    fn engine_ipc_panel(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(ui, "SOVEREIGN AUTONOMOUS CONTROL CENTER", CYAN);
                for net in [
                    crate::treasury::TradingNetwork::Testnet,
                    crate::treasury::TradingNetwork::Mainnet,
                ] {
                    let selected = self.selected_network == net;
                    let col = if net.is_testnet() {
                        CYAN
                    } else {
                        Color32::from_rgb(245, 194, 92)
                    };
                    if ui
                        .selectable_label(
                            selected,
                            RichText::new(net.label()).monospace().strong().color(col),
                        )
                        .clicked()
                    {
                        self.switch_network(net);
                    }
                }
                if let Some(ref st) = self.engine_ipc_state {
                    pill(
                        ui,
                        &format!(
                            "PID {} · {} · {} · TICKS {} · POS {} · STOPS {}",
                            st.pid,
                            st.network.to_uppercase(),
                            st.mode,
                            st.engine_ticks,
                            st.open_positions,
                            if st.protective_stops_verified {
                                "OK"
                            } else {
                                "UNVERIFIED"
                            }
                        ),
                        if st.emergency_suspended {
                            Color32::from_rgb(247, 95, 105)
                        } else if st.entries_paused {
                            AMBER
                        } else if st.ok {
                            EMERALD
                        } else {
                            AMBER
                        },
                    );
                } else {
                    pill(ui, "ENGINE OFFLINE (SAFE DORMANT)", AMBER);
                }
                if let Some(ref res) = self.last_resource_snap {
                    if res.throttle.active {
                        pill(
                            ui,
                            &format!("AUTO-THROTTLED ({} FPS)", res.throttle.recommended_frame_cap),
                            AMBER,
                        );
                    }
                }
            });

            if let Some(ref st) = self.engine_ipc_state {
                let sup_str = match st.supervisor_pid {
                    Some(spid) => format!(
                        "Watchdog PID {spid} ({})",
                        if st.supervisor_alive { "ALIVE" } else { "LOST" }
                    ),
                    None => "Unsupervised".into(),
                };
                ui.label(
                    RichText::new(format!(
                        "Account: {} · {} · Strategy: {} ({}) · Equity: {} · DD: {}% · PnL (D/S): ${} / ${} · Fills/Fees/Funding: {} / ${} / ${} · Tick {}ms · Recovery: {}",
                        if st.account_masked.is_empty() { "unbound" } else { &st.account_masked },
                        sup_str,
                        if st.active_strategy_id.is_empty() { "idle" } else { &st.active_strategy_id },
                        if st.active_regime.is_empty() { "n/a" } else { &st.active_regime },
                        st.equity_usd.as_deref().unwrap_or("n/a"),
                        st.drawdown_pct.as_deref().unwrap_or("n/a"),
                        st.daily_pnl_usd,
                        st.session_pnl_usd,
                        st.settled_fills_count,
                        st.settled_fees_usd,
                        st.settled_funding_usd,
                        st.tick_latency_ms,
                        st.recovery_status,
                    ))
                    .monospace()
                    .small()
                    .color(MUTED),
                );
                if st.pilot_active {
                    ui.label(
                        RichText::new(format!(
                            "ACTIVE {} SESSION {} · limits [{}] · session_rem={}s · lease_rem={}s",
                            st.network.to_uppercase(),
                            st.active_pilot_session_id.as_deref().unwrap_or("n/a"),
                            st.pilot_limits_summary,
                            st.pilot_session_remaining_secs.unwrap_or(0),
                            st.pilot_lease_remaining_secs.unwrap_or(0),
                        ))
                        .monospace()
                        .small()
                        .color(EMERALD),
                    );
                }
                if !st.entry_block_reason.is_empty() {
                    ui.label(
                        RichText::new(entry_hold_explanation(&st.entry_block_reason))
                            .small()
                            .color(AMBER),
                    )
                    .on_hover_text(&st.entry_block_reason);
                } else if let Some(decision) = st.recent_decisions.last() {
                    ui.label(
                        RichText::new(format!(
                            "Latest engine decision · {} — {}",
                            decision.outcome, decision.reason
                        ))
                        .small()
                        .color(MUTED),
                    );
                }
            }

            // Onboarding + discovery quick strip
            if !self.treasury.is_wallet_configured() {
                ui.horizontal_wrapped(|ui| {
                    ui.colored_label(
                        AMBER,
                        format!(
                            "No {} wallet configured yet.",
                            self.selected_network.label()
                        ),
                    );
                    if ui.button("Configure Dedicated Wallet ->").clicked() {
                        self.open_workspace(Workspace::Treasury);
                    }
                });
            } else if !self.treasury.is_venue_verified() {
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            !self.treasury.verifying(),
                            egui::Button::new(format!(
                                "Discover {} Collateral & Instruments",
                                self.selected_network.label()
                            )),
                        )
                        .clicked()
                    {
                        self.treasury.trigger_active_wallet_discovery(ui.ctx());
                    }
                    if self.treasury.verifying() {
                        ui.spinner();
                        ui.label("Discovering collateral & perpetual constraints...");
                    }
                });
            }

            if let Some(error) = self.treasury.verification_error() {
                ui.colored_label(AMBER, error);
            }

            let cfg_sha = self.treasury.selected_strategy_config_sha3();
            let trusted = self.treasury.cached_trusted_readiness(ui.ctx());
            let reviewed_risk = self.engine_ipc_state.as_ref()
                .map(|state| state.deployed_risk_policy_sha3.clone())
                .filter(|digest| digest.len() == 64)
                .or_else(|| crate::aegis_sovereign::SovereignRiskPolicy::default().policy_sha3().ok());
            let treasury_ok = self.treasury_ready_for_activation();
            let built_limits = self.build_owner_pilot_limits();

            ui.separator();
            section_title(ui, "PREPARE LEVIATHAN", CYAN);
            if self.supervised_session_active() {
                ui.label("The supervised worker schedules research using the approved session markets.");
                if let Some(decision) = self.engine_ipc_state.as_ref().and_then(|state| {
                    state.recent_decisions.iter().rev().find(|decision| {
                        decision.strategy == "Shadow research"
                    })
                }) {
                    ui.label(format!("Latest worker research update: {}", decision.reason));
                }
            } else if self.auto_research_rx.is_some() {
                ui.label("Hydra is checking strategies against historical market data.");
            } else if let Some(next_cycle) = self.next_preparation_cycle {
                let research_paused = self.last_resource_snap.as_ref()
                    .is_some_and(|snapshot| snapshot.throttle.pause_background_research);
                if research_paused {
                    ui.label("Research is waiting for system load to fall.");
                } else {
                    match self.pending_preparation_research {
                        Some(PreparationResearch::InitialPublicPreparation) => {
                            ui.label("Hydra has queued historical research using public market data.");
                        }
                        Some(_) if self.treasury.is_wallet_configured() => {
                            ui.label("Hydra is waiting for verified wallet and market data before starting research.");
                        }
                        Some(_) => {
                            ui.label("Finish wallet setup in Treasury. Hydra will start research after verification.");
                        }
                        None => {
                            let wait = next_cycle.saturating_duration_since(Instant::now());
                            ui.label(format!("Next research check in about {} min.", wait.as_secs().div_ceil(60)));
                        }
                    }
                }
            }
            if let Some(wallet) = self.treasury.verification() {
                ui.label(format!(
                    "Available collateral: ${:.2} · Account equity: ${:.2} · Markets discovered: {}",
                    wallet.withdrawable_collateral_usd,
                    wallet.account_equity_usd,
                    self.treasury.discovered_instrument_count(),
                ));
                if self.pilot_symbols_csv.trim().is_empty() {
                    let hold = self.boundaries_proposed_for_wallet.as_ref()
                        .and_then(|proposal| proposal.hold.as_deref())
                        .unwrap_or("No markets are selected for the proposed session.");
                    ui.colored_label(AMBER, hold);
                }
                if let Some(strategy_size) = self.treasury.selected_strategy_config()
                    .entry_notional_for_equity(wallet.account_equity_usd)
                    .ok()
                    .filter(|size| *size < rust_decimal::Decimal::TEN)
                {
                    ui.colored_label(AMBER, format!(
                        "At the verified equity, this strategy would size an entry at ${strategy_size:.2}. The venue minimum is $10 before fees. Hydra skips entries below that minimum."
                    ));
                }
                let verified_label = format!("Verified at {}", wallet.verified_at);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(verified_label).small().color(MUTED));
                    if ui
                        .add_enabled(!self.treasury.verifying(), egui::Button::new("Refresh collateral and markets"))
                        .on_hover_text("Update account and market data before reviewing session boundaries.")
                        .clicked()
                    {
                        self.treasury.trigger_active_wallet_discovery(ui.ctx());
                    }
                    if self.treasury.verifying() {
                        ui.spinner();
                        ui.label("Refreshing");
                    }
                });
            }
            ui.label(if treasury_ok {
                "Treasury verified and authorized for the selected network."
            } else if self.treasury.verifying() {
                "Wait for the wallet and market refresh to finish."
            } else {
                "Complete wallet verification, authorization and risk acknowledgment in Treasury."
            });
            if !treasury_ok && ui.button("Open selected network Treasury").clicked() {
                self.open_workspace(Workspace::Treasury);
            }
            if treasury_ok && (self.selected_network.is_testnet() || trusted.all_satisfied) {
                if let (Ok(limits), Some(risk)) = (&built_limits, &reviewed_risk) {
                    let consent = if self.selected_network.is_testnet() {
                        crate::live_gate::autonomous_testnet_consent_text(limits)
                    } else {
                        crate::live_gate::restricted_pilot_consent_text(limits)
                    };
                    ui.collapsing("Review and approve this session's financial limits", |ui| {
                        ui.label(format!("Strategy for this session: {}", limits.qualified_strategy_id));
                        ui.label(&consent);
                        if ui.button("Approve these session boundaries").clicked() {
                            let Some(wallet) = self.verified_wallet_scope() else { return; };
                            self.pilot_approved_scope = Some(ApprovedPilotScope {
                                consent,
                                expected_strategy: cfg_sha.clone(),
                                expected_risk: risk.clone(),
                                limits: limits.clone(),
                                wallet,
                            });
                        }
                    });
                }
            }
            use crate::trusted_evidence::TrustedEvidenceKind;
            let evidence_missing = |kind| {
                !trusted.statuses.iter().any(|status| status.kind == kind && status.satisfied)
            };
            let historical_missing = evidence_missing(TrustedEvidenceKind::HistoricalOosQualification);
            let paper_missing = evidence_missing(TrustedEvidenceKind::PublicPaperLifecycle);
            if self.selected_network.is_mainnet() {
                ui.label("Restricted Mainnet sessions require current strategy, paper lifecycle and Testnet evidence. Unattended Mainnet certification is a separate gate.");
                if trusted.statuses.is_empty() {
                    ui.label("Qualification evidence is unavailable or still being checked.");
                }
                if self.auto_public_paper_rx.is_some() {
                    ui.label("Public paper preparation is running on public market data.");
                }
                for status in &trusted.statuses {
                    let (label, next_action) = match status.kind {
                        TrustedEvidenceKind::HistoricalOosQualification => (
                            "Historical strategy",
                            "Awaken Leviathan restores a valid saved strategy or runs the historical laboratory.",
                        ),
                        TrustedEvidenceKind::PublicPaperLifecycle => (
                            "Public paper lifecycle",
                            "Awaken Leviathan collects and verifies this evidence using public market data.",
                        ),
                        TrustedEvidenceKind::TestnetExecutionProof => (
                            "Testnet execution",
                            "Authorize a dedicated Testnet wallet and select Run Testnet proof trade on that network.",
                        ),
                    };
                    ui.label(format!(
                        "{label} · {} · {}",
                        if status.satisfied { "Verified" } else { "Required" },
                        status.reason,
                    ));
                    if !status.satisfied {
                        ui.label(RichText::new(next_action).small().color(AMBER));
                    }
                }
                if let Some(note) = &self.auto_public_paper_note {
                    ui.label(note);
                }
                let testnet_proof_incomplete = !trusted.statuses.iter().any(|status| {
                    status.kind == TrustedEvidenceKind::TestnetExecutionProof
                        && status.satisfied
                        && status.verified_net_settlement_usdc.is_some()
                });
                if testnet_proof_incomplete
                    && ui.button("Open Testnet proof controls").clicked()
                {
                    self.switch_network(crate::treasury::TradingNetwork::Testnet);
                    return;
                }
            }
            ui.horizontal_wrapped(|ui| {
                if self.engine_ipc_state.is_none()
                    && ui.button("Start Safe Observation").clicked()
                {
                    self.spawn_supervised_engine_worker(false);
                }
            });

            // Unified Operational Controls Bar
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let start_label = if self.engine_ipc_state.as_ref().is_some_and(|s| s.pilot_active) {
                    format!("Leviathan Active ({})", self.selected_network.label())
                } else {
                    "AWAKEN LEVIATHAN".into()
                };
                let testnet_proof_running =
                    self.selected_network.is_testnet() && self.auto_testnet_proof_rx.is_some();
                if testnet_proof_running {
                    ui.label("Testnet proof owns this wallet until it finishes checking for residual exposure.");
                }
                let prepare_research = self.auto_research_rx.is_none()
                    && if self.selected_network.is_testnet() {
                        self.treasury.is_wallet_configured()
                            && self.treasury.selected_strategy_config_path().is_none()
                            && !self.strategy_scope_in_use()
                    } else {
                        historical_missing
                    };
                let prepare_paper = self.selected_network.is_mainnet()
                    && paper_missing && self.auto_public_paper_rx.is_none();
                let can_prepare = !self.treasury.is_suspended()
                    && !self.engine_ipc_state.as_ref().is_some_and(|state| state.pilot_active)
                    && self.pending_auto_activate.is_none()
                    && ((!self.treasury.is_venue_verified() && !self.treasury.verifying())
                        || prepare_research || prepare_paper);
                let worker_compatible = self.engine_ipc_state.as_ref().is_none_or(|state| {
                    state.deployed_strategy_config_sha3 == cfg_sha
                });
                let activation_hold = self.engine_ipc_state.as_ref().and_then(|state| {
                    worker_activation_hold(state, chrono::Utc::now().timestamp_millis())
                });
                let worker_recovered = activation_hold.is_none();
                if let Some(hold) = activation_hold {
                    ui.colored_label(AMBER, hold);
                } else if !worker_compatible {
                    ui.colored_label(AMBER, "The worker loaded a different strategy. Use Graceful Shutdown before starting a replacement.");
                }
                let (can_start_click, start_block_hint) = match &built_limits {
                    Ok(lim) => {
                        let req_consent = if self.selected_network.is_testnet() {
                            crate::live_gate::autonomous_testnet_consent_text(lim)
                        } else {
                            crate::live_gate::restricted_pilot_consent_text(lim)
                        };
                        let consent_ok = reviewed_risk.as_ref().is_some_and(|risk| {
                            self.pilot_approved_scope.as_ref().is_some_and(|scope|
                                scope.consent == req_consent
                                    && scope.expected_strategy == cfg_sha
                                    && scope.expected_risk == *risk
                                    && scope.limits == *lim
                                    && self.wallet_scope_is_current(&scope.wallet))
                        });
                        let net_gate_ok = self.selected_network.is_testnet() || trusted.all_satisfied;
                        let already_active = self
                            .engine_ipc_state
                            .as_ref()
                            .is_some_and(|s| s.pilot_active);
                        let hint = if self.treasury.verifying() {
                            "Wait for wallet verification and market discovery to finish.".into()
                        } else if self.treasury.verification_error().is_some() {
                            "Retry wallet verification using the discovery control above.".into()
                        } else if !treasury_ok {
                            format!("Authorize {} wallet in Treasury first", self.selected_network.label())
                        } else if !net_gate_ok {
                            "Complete the missing strategy, public paper or Testnet evidence listed in Prepare Leviathan.".into()
                        } else if already_active {
                            "A supervised session is active on this network.".into()
                        } else if testnet_proof_running {
                            "Wait for the Testnet proof to finish before starting the supervised session.".into()
                        } else if self.pending_auto_activate.is_some() {
                            "Waiting for the supervised worker to connect.".into()
                        } else if let Some(hold) = activation_hold {
                            hold.into()
                        } else if !worker_compatible {
                            "The worker loaded a different strategy. Use Graceful Shutdown before starting a replacement.".into()
                        } else if !consent_ok {
                            "Review and approve the current session boundaries below".into()
                        } else {
                            "Launch WatchdogSupervisor + EngineWorker & authorize autonomous operation".into()
                        };
                        (!already_active && !testnet_proof_running && worker_compatible && worker_recovered && self.pending_auto_activate.is_none() && treasury_ok && net_gate_ok && consent_ok, hint)
                    }
                    Err(e) => (false, format!("Invalid limits: {e}")),
                };
                if !can_start_click
                    && !self.engine_ipc_state.as_ref().is_some_and(|state| state.pilot_active)
                    && activation_hold.is_none()
                    && worker_compatible
                {
                    ui.colored_label(AMBER, &start_block_hint);
                }
                if ui
                    .add_enabled(
                        can_start_click || can_prepare,
                        egui::Button::new(RichText::new(start_label).strong().color(EMERALD)),
                    )
                    .on_disabled_hover_text(&start_block_hint)
                    .on_hover_text(if can_prepare && !can_start_click {
                        "Start available preparation. Trading requires separate approval of the current session boundaries."
                    } else {
                        &start_block_hint
                    })
                    .clicked()
                {
                    let next_cycle = Instant::now() + PREPARATION_INTERVAL;
                    self.next_preparation_cycle = Some(next_cycle);
                    self.next_paper_preparation_cycle = Some(next_cycle);
                    if !can_start_click {
                        if !self.treasury.is_wallet_configured() {
                            if self.selected_network.is_testnet()
                                && self.treasury.selected_strategy_config_path().is_none()
                            {
                                self.pending_preparation_research =
                                    Some(PreparationResearch::InitialPreparation);
                                self.next_preparation_cycle = Some(Instant::now());
                            }
                            self.open_workspace(Workspace::Treasury);
                        } else if !self.treasury.is_venue_verified() {
                            self.treasury.trigger_active_wallet_discovery(ui.ctx());
                        }
                        if prepare_research {
                            self.pending_preparation_research = Some(
                                if self.treasury.is_wallet_configured() {
                                    PreparationResearch::InitialPreparation
                                } else {
                                    PreparationResearch::InitialPublicPreparation
                                },
                            );
                            self.next_preparation_cycle = Some(Instant::now());
                        }
                        if prepare_paper {
                            self.next_paper_preparation_cycle = Some(Instant::now());
                        }
                    } else if let Ok(lim) = built_limits.clone() {
                        let Some(approval) = self.pilot_approved_scope.take() else { return; };
                        let sup_ready = self
                            .engine_ipc_state
                            .as_ref()
                            .is_some_and(|s| s.supervisor_pid.is_some() && s.supervisor_alive);
                        if sup_ready {
                            self.send_activation_command(
                                self.selected_network, lim, approval.consent,
                                approval.expected_strategy, approval.expected_risk,
                            );
                        } else {
                            self.pending_auto_activate = Some(PendingActivation {
                                network: self.selected_network,
                                approval,
                                deadline: Instant::now() + Duration::from_secs(90),
                                worker_pid: None,
                            });
                            self.spawn_supervised_engine_worker(true);
                        }
                    }
                }

                let is_paused = self.engine_ipc_state.as_ref().is_some_and(|s| s.entries_paused);
                if ui
                    .add_enabled(
                        self.engine_ipc_state.is_some() && !is_paused,
                        egui::Button::new("Pause New Entries"),
                    )
                    .on_disabled_hover_text("Start the supervised engine first. If it is already paused, no action is needed.")
                .clicked()
                {
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::PauseNewEntries {
                            reason: self.owner_pause_reason.clone(),
                        },
                    );
                }
                if ui
                    .add_enabled(
                        self.engine_ipc_state.is_some() && is_paused,
                        egui::Button::new("Resume Authorized Operation"),
                    )
                    .on_disabled_hover_text("Connect to a paused supervised engine with an authorized session.")
                .clicked()
                {
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::ResumeEntries {
                            reason: "Resumed by owner".into(),
                        },
                    );
                }
                if ui
                    .button(RichText::new("Emergency Suspend").color(Color32::from_rgb(247, 95, 105)))
                    .clicked()
                {
                    self.pending_auto_activate = None;
                    self.treasury
                        .trigger_emergency_suspension("Cockpit Emergency Suspend");
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::EmergencySuspend {
                            reason: "Operator Cockpit emergency suspend".into(),
                        },
                    );
                }
                if ui
                    .button("Stop Cockpit Background Tasks")
                    .on_hover_text(
                        "Stops the cockpit's nonessential tasks and recurring preparation. Supervised research follows the engine grant.",
                    )
                    .clicked()
                {
                    let n = self.task_registry.stop_nonessential_tasks();
                    self.next_preparation_cycle = None;
                    self.pending_preparation_research = None;
                    self.next_paper_preparation_cycle = None;
                    self.engine_ipc_notice = Some(format!(
                        "Stopped {n} non-essential background task(s); essential engine & protective stops remain untouched."
                    ));
                }
                if ui
                    .add_enabled(
                        self.engine_ipc_state.is_some(),
                        egui::Button::new("Graceful Shutdown"),
                    )
                    .on_disabled_hover_text("Start or reconnect to the supervised engine before requesting shutdown.")
                .clicked()
                {
                    self.pending_auto_activate = None;
                    self.next_preparation_cycle = None;
                    self.pending_preparation_research = None;
                    self.next_paper_preparation_cycle = None;
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::GracefulShutdown,
                    );
                }
            });

            // Testnet preparation and supervised worker controls.
            ui.horizontal_wrapped(|ui| {
                let res_busy = self.auto_research_rx.is_some();
                let supervised = self.supervised_session_active();
                if self.selected_network.is_testnet() && ui
                    .add_enabled(
                        !res_busy && !supervised,
                        egui::Button::new("Run Autonomous Research & Qualification"),
                    )
                    .on_disabled_hover_text(if supervised {
                        "The supervised worker runs research within the approved market scope."
                    } else {
                        "Research is already running. Check Active Tasks for progress."
                    })
                .clicked()
                {
                    self.start_autonomous_research(ui.ctx(), false, self.strategy_scope_in_use());
                }
                if self.selected_network.is_testnet() {
                    let tn_busy = self.auto_testnet_proof_rx.is_some();
                    let engine_owns_wallet = self.pending_auto_activate.is_some()
                        || self.engine_ipc_state.as_ref().is_some_and(|state| {
                            state.pilot_active || !state.account_masked.is_empty()
                        });
                    if ui
                        .add_enabled(
                            !tn_busy && treasury_ok && !engine_owns_wallet,
                            egui::Button::new("Run Testnet proof trade"),
                        )
                        .on_disabled_hover_text(if engine_owns_wallet {
                            "Finish the supervised Testnet session and shut down its worker before running proof on this wallet."
                        } else {
                            "Verify and authorize the dedicated Testnet wallet first. Check Active Tasks if a proof is running."
                        })
                        .on_hover_text("Places and closes a Testnet position within the reviewed order budget.")
                .clicked()
                    {
                        self.start_auto_testnet_proof(ui.ctx());
                    }
                }
                if ui.button("Refresh Engine State").clicked() {
                    self.send_engine_ipc_command(crate::engine_ipc::EngineControlCommand::GetState);
                }
                if ui.button("Maintenance Readiness").clicked() {
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::MaintenanceReadiness,
                    );
                }
                if self.engine_ipc_state.as_ref().is_some_and(|s| s.pilot_active)
                    && ui.button("Revoke Active Grant").clicked()
                {
                    self.send_engine_ipc_command(
                        crate::engine_ipc::EngineControlCommand::RevokePilot {
                            reason: "Owner revoked grant via Cockpit".into(),
                        },
                    );
                }
            });

            if let Some(ref res) = self.last_research_outcome {
                ui.label(
                    RichText::new(format!(
                        "Research [{}]: {} · Holdout {:+.2}% · WF OOS {:+.2}% · PF {} · DD {:.2}% ({})",
                        res.recommended_strategy_id,
                        res.verdict_label,
                        res.holdout_return_pct,
                        res.wf_mean_oos_pct,
                        res.profit_factor.map_or_else(|| "unavailable".into(), |pf| format!("{pf:.2}")),
                        res.max_drawdown_pct,
                        res.explanation
                    ))
                    .monospace()
                    .small()
                    .color(if res.qualified_for_mainnet { EMERALD } else { AMBER }),
                );
            }
            if self.selected_network.is_testnet() {
                if let Some(ref tn_note) = self.auto_testnet_proof_note {
                    ui.label(RichText::new(tn_note).small().color(CYAN));
                }
            }

            if self.engine_ipc_state.as_ref().is_some_and(|s| s.pilot_active) {
                ui.horizontal_wrapped(|ui| {
                    let session_id = self.engine_ipc_state.as_ref()
                        .filter(|state| state.supervisor_alive && !state.emergency_suspended)
                        .and_then(|state| state.active_pilot_session_id.as_ref())
                        .filter(|id| !id.is_empty());
                    if ui.add_enabled(session_id.is_some(), egui::Button::new("Renew Supervision Lease"))
                        .on_disabled_hover_text("Wait for the worker to report an active supervised session.")
                        .clicked()
                    {
                        if let Some(session_id) = session_id.cloned() {
                            self.send_engine_ipc_command(
                                crate::engine_ipc::EngineControlCommand::RenewPilotSupervision { session_id },
                            );
                        }
                    }
                    ui.add(
                        egui::TextEdit::singleline(&mut self.pilot_close_confirm_input)
                            .hint_text(crate::engine_ipc::CONTROLLED_CLOSE_CONFIRMATION)
                            .desired_width(220.0),
                    );
                    let close_match = self.pilot_close_confirm_input.trim()
                        == crate::engine_ipc::CONTROLLED_CLOSE_CONFIRMATION;
                    if ui
                        .add_enabled(
                            close_match,
                            egui::Button::new("Controlled Close & Shutdown"),
                        )
                        .on_disabled_hover_text("Review the selected session and enter the displayed close confirmation.")
                .clicked()
                    {
                        let confirm = self.pilot_close_confirm_input.trim().to_string();
                        self.pilot_close_confirm_input.clear();
                        self.send_engine_ipc_command(
                            crate::engine_ipc::EngineControlCommand::ControlledCloseAndShutdown {
                                confirmation: confirm,
                            },
                        );
                    }
                });
            }

            ui.collapsing(
                RichText::new(format!(
                    "{} Financial Boundaries, Qualification Blockers & Explicit Owner Consent",
                    self.selected_network.label()
                ))
                .small()
                .strong()
                .color(AMETHYST),
                |ui| {
                    if self.selected_network.is_mainnet() {
                        ui.label(
                            RichText::new(format!(
                                "Mainnet TrustStore Eligibility ({}): {} · Config sha3={}…",
                                trusted.build_identity,
                                if trusted.all_satisfied {
                                    "ALL SATISFIED"
                                } else {
                                    "LOCKED"
                                },
                                &cfg_sha[..16.min(cfg_sha.len())],
                            ))
                            .monospace()
                            .small()
                            .color(if trusted.all_satisfied { EMERALD } else { AMBER }),
                        );
                        for st in &trusted.statuses {
                            if !st.satisfied {
                                ui.label(
                                    RichText::new(format!("  [BLOCKED] {:?}: {}", st.kind, st.reason))
                                        .monospace()
                                        .small()
                                        .color(Color32::from_rgb(247, 95, 105)),
                                );
                            }
                        }
                    } else {
                        ui.label(
                            RichText::new(
                                "TESTNET SANDBOX: Autonomous execution uses valueless Testnet funds independently of Mainnet profitability certification while enforcing full AEGIS, Vault isolation & Watchdog limits.",
                            )
                            .small()
                            .color(CYAN),
                        );
                    }
                    if ui.button("Auto-Propose Boundaries from Discovered Collateral").clicked() {
                        self.maybe_auto_propose_limits(true);
                    }
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Max Cap $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_capital_usd).desired_width(56.0));
                        ui.label("Max Order $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_order_usd).desired_width(56.0));
                        ui.label("Max Pos $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_pos_usd).desired_width(56.0));
                        ui.label("Max Agg $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_agg_usd).desired_width(56.0));
                        ui.label("Max Pos Count");
                        ui.add(egui::DragValue::new(&mut self.pilot_max_positions).range(1..=10));
                        ui.label("Lev x");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_leverage).desired_width(40.0));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Daily Loss $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_daily_loss_usd).desired_width(56.0));
                        ui.label("Session Loss $");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_session_loss_usd).desired_width(56.0));
                        ui.label("Max DD Ratio");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_max_drawdown_ratio).desired_width(56.0));
                        ui.label("Duration (m)");
                        ui.add(egui::DragValue::new(&mut self.pilot_duration_mins).range(5..=240));
                        ui.label("Lease (m)");
                        ui.add(egui::DragValue::new(&mut self.pilot_lease_mins).range(2..=60));
                    });
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Instruments CSV");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_symbols_csv).desired_width(140.0));
                        ui.label("Strategy ID");
                        ui.add(egui::TextEdit::singleline(&mut self.pilot_strategy_id_input).desired_width(160.0));
                    });
                    match &built_limits {
                        Ok(limits) => {
                            let required_consent = if self.selected_network.is_testnet() {
                                crate::live_gate::autonomous_testnet_consent_text(limits)
                            } else {
                                crate::live_gate::restricted_pilot_consent_text(limits)
                            };
                            ui.label(
                                RichText::new(format!("Session authorization:\n{required_consent}"))
                                    .monospace()
                                    .small()
                                    .color(AMBER),
                            );
                            if let Some(risk) = &reviewed_risk {
                                ui.label(format!("Strategy digest: {cfg_sha}"));
                                ui.label(format!("Risk policy digest: {risk}"));
                            }

                        }
                        Err(err) => {
                            ui.colored_label(Color32::from_rgb(247, 95, 105), format!("Limits invalid: {err}"));
                        }
                    }
                },
            );

            ui.collapsing(
                RichText::new("Decision & Rejection Explanations + Active Tasks & Resource Monitor")
                    .small()
                    .strong()
                    .color(CYAN),
                |ui| {
                    if let Some(ref res) = self.last_resource_snap {
                        let ram_str = match (res.ram_available_mb, res.ram_total_mb) {
                            (Some(a), Some(t)) => format!("{a}/{t} MB free"),
                            _ => "n/a".into(),
                        };
                        ui.label(
                            RichText::new(format!(
                                "Host: {} cores · RAM {} · Disk {} MB free · Smoothed UI-build p95 {:.1}ms · Engine tick {}ms · Throttle: {} ({})",
                                res.logical_cores,
                                ram_str,
                                res.available_disk_mb.unwrap_or(0),
                                res.ui_frame_ms,
                                res.engine_tick_ms,
                                if res.throttle.active { "ACTIVE" } else { "OFF" },
                                res.throttle.reason
                            ))
                            .monospace()
                            .small()
                            .color(if res.throttle.active { AMBER } else { MUTED }),
                        );
                    }
                    let tasks = self.task_registry.snapshot();
                    if !tasks.is_empty() {
                        for t in tasks.iter().rev().take(6) {
                            ui.label(
                                RichText::new(format!(
                                    "  [{}] {} ({:?}, {}%) — {}",
                                    if t.essential { "ESSENTIAL" } else { "BG" },
                                    t.kind.label(),
                                    t.status,
                                    t.progress_pct,
                                    t.detail
                                ))
                                .monospace()
                                .small()
                                .color(if t.essential { EMERALD } else { CYAN }),
                            );
                        }
                    }
                    if let Some(ref st) = self.engine_ipc_state {
                        if !st.recent_decisions.is_empty() {
                            ui.separator();
                            for dec in st.recent_decisions.iter().rev().take(8) {
                                ui.label(
                                    RichText::new(format!(
                                        "  {} · {} · [{}] — {}",
                                        dec.symbol, dec.strategy, dec.outcome, dec.reason
                                    ))
                                    .monospace()
                                    .small()
                                    .color(if dec.outcome == "filled" {
                                        EMERALD
                                    } else if dec.outcome.contains("disabled") || dec.outcome.contains("rejected") {
                                        AMBER
                                    } else {
                                        MUTED
                                    }),
                                );
                            }
                        }
                    }
                },
            );

            if let Some(ref note) = self.engine_ipc_notice {
                ui.label(RichText::new(note).small().monospace().color(AMBER));
            }
        });
    }

    fn synapse_section(&mut self, ui: &mut egui::Ui) {
        ui.group(|ui| {
            ui.horizontal_wrapped(|ui| {
                section_title(
                    ui,
                    "SYNAPSE NERVOUS SYSTEM  ·  DURABLE PAPER CLIENT (SIMULATION ONLY)",
                    AMETHYST,
                );
                pill(
                    ui,
                    &self.synapse.status,
                    if self.synapse.error.is_some() { AMBER } else { CYAN },
                );
            });
            ui.horizontal_wrapped(|ui| {
                for (kind, label) in [
                    (
                        crate::paper_store::PaperSessionKind::PublicPaper,
                        "Public Market Paper Service",
                    ),
                    (
                        crate::paper_store::PaperSessionKind::OfflineDemo,
                        "Offline Synthetic Demo (Fixture)",
                    ),
                ] {
                    if ui
                        .selectable_label(self.synapse.active_kind == kind, label)
                        .clicked()
                    {
                        self.synapse.active_kind = kind;
                        self.synapse.last_seen_event_seq = 0;
                        self.synapse.confirm_reset_target = None;
                        self.synapse.request_refresh(ui.ctx());
                    }
                }
            });

            if let Some(sess) = self.synapse.active_session().cloned() {
                ui.label(
                    RichText::new(format!(
                        "Session {} · {} · cycle {} · strategy={} · DB={}",
                        sess.session_id,
                        sess.kind.label(),
                        sess.cycle_count,
                        sess.strategy_version,
                        self.synapse
                            .store
                            .as_ref()
                            .map(|s| s.db_path().display().to_string())
                            .unwrap_or_else(|| "unavailable".into())
                    ))
                    .monospace()
                    .small()
                    .color(MUTED),
                );
                ui.horizontal_wrapped(|ui| {
                    match self.synapse.active_kind {
                        crate::paper_store::PaperSessionKind::PublicPaper => {
                            let running = self.synapse.ipc_status.is_some();
                            let paused = self
                                .synapse
                                .ipc_status
                                .as_ref()
                                .is_some_and(|r| r.paused);
                            if !running {
                                if ui
                                    .button("Start Detached Paper Service")
                                    .on_hover_text("Start independent headless paper engine service with WebSocket ingestion (survives cockpit close)")
                                    .clicked()
                                {
                                    if let (Some(ref store), Some(ref root)) =
                                        (&self.synapse.store, &self.synapse.service_root)
                                    {
                                        match crate::paper_service::PaperServiceClient::spawn_detached(
                                            root,
                                            store.db_path(),
                                            &sess.session_id,
                                            5,
                                        ) {
                                            Ok(pid) => {
                                                self.synapse.status = format!("STARTED DETACHED SERVICE (PID {pid})");
                                                self.synapse.error = None;
                                            }
                                            Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                        }
                                    }
                                }
                                if ui
                                    .button("Start Supervised (Watchdog)")
                                    .on_hover_text("Launch external WatchdogSupervisor monitoring heartbeat progress, restart budget & exponential backoff")
                                    .clicked()
                                {
                                    if let (Some(ref store), Some(ref root)) =
                                        (&self.synapse.store, &self.synapse.service_root)
                                    {
                                        match crate::paper_service::PaperServiceClient::spawn_watchdog_supervised(
                                            root,
                                            store.db_path(),
                                            &sess.session_id,
                                            5,
                                            4,
                                        ) {
                                            Ok(pid) => {
                                                self.synapse.status = format!("WATCHDOG SUPERVISOR ACTIVE (PID {pid})");
                                                self.synapse.error = None;
                                            }
                                            Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                        }
                                    }
                                }
                            } else {
                                if ui
                                    .button(if paused { "Resume Service" } else { "Pause Service" })
                                    .clicked()
                                {
                                    if let Some(ref root) = self.synapse.service_root {
                                        let cmd = if paused {
                                            crate::paper_service::PaperControlCommand::Resume
                                        } else {
                                            crate::paper_service::PaperControlCommand::Pause
                                        };
                                        self.synapse.send_service_command(
                                            ui.ctx(),
                                            root.clone(),
                                            sess.session_id.clone(),
                                            cmd,
                                        );
                                    }
                                }
                                if ui.button("Stop Service").clicked() {
                                    if let Some(ref root) = self.synapse.service_root {
                                        self.synapse.send_service_command(
                                            ui.ctx(),
                                            root.clone(),
                                            sess.session_id.clone(),
                                            crate::paper_service::PaperControlCommand::Stop,
                                        );
                                    }
                                }
                            }
                            if ui.small_button("New Public Session").clicked() {
                                if let Some(ref store) = self.synapse.store {
                                    match store.create_session(
                                        crate::paper_store::PaperSessionKind::PublicPaper,
                                        "Public Market Paper",
                                        crate::paper_pipeline::SynapsePipelineConfig::default(),
                                    ) {
                                        Ok(ns) => {
                                            self.synapse.public_session = Some(ns);
                                            self.synapse.last_seen_event_seq = 0;
                                            self.synapse.error = None;
                                        }
                                        Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                    }
                                }
                            }
                        }
                        crate::paper_store::PaperSessionKind::OfflineDemo => {
                            if ui
                                .button("Run 1 Demo Cycle (SYNTHETIC FIXTURE)")
                                .on_hover_text("Advance isolated offline synthetic fixture session in paper_sessions.db (not public market data)")
                                .clicked()
                            {
                                if let Some(ref store) = self.synapse.store {
                                    match store.load_pipeline(&sess.session_id) {
                                        Ok(mut pipe) => {
                                            let prev_closed = pipe.ledger.closed_trades.len();
                                            let before_ev = pipe.bus.total_published();
                                            match pipe.run_deterministic_demo_step() {
                                                Ok(sum) => {
                                                    let new_evs: Vec<_> = pipe
                                                        .bus
                                                        .all_chronological()
                                                        .filter(|e| e.event_id > before_ev)
                                                        .cloned()
                                                        .collect();
                                                    let mut demo_marks = std::collections::BTreeMap::new();
                                                    for (sym, pos) in &pipe.ledger.open_positions {
                                                        demo_marks.insert(sym.clone(), pos.entry_price);
                                                    }
                                                    if let Err(e) = store.commit_cycle(
                                                        &sess.session_id,
                                                        &pipe,
                                                        &sum,
                                                        prev_closed,
                                                        &new_evs,
                                                        &demo_marks,
                                                        crate::synapse_bus::DataProvenance::SyntheticTestFixture,
                                                        None,
                                                    ) {
                                                        self.synapse.error = Some(format!("{e:#}"));
                                                    } else {
                                                        self.synapse.error = None;
                                                        self.synapse.request_refresh(ui.ctx());
                                                    }
                                                }
                                                Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                            }
                                        }
                                        Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                    }
                                }
                            }
                        }
                        crate::paper_store::PaperSessionKind::HistoricalReplay => {}
                    }

                    if self.synapse.ipc_status.is_none()
                        && !matches!(
                            sess.status,
                            crate::paper_store::PaperSessionStatus::Running
                                | crate::paper_store::PaperSessionStatus::Paused
                        )
                    {
                        if ui.small_button("Archive Session").clicked() {
                            if let (Some(ref store), Some(ref root)) =
                                (&self.synapse.store, &self.synapse.service_root)
                            {
                                match store.archive_session_guarded(root, &sess.session_id) {
                                    Ok(()) => self.synapse.request_refresh(ui.ctx()),
                                    Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                }
                            }
                        }
                        if self.synapse.confirm_reset_target.as_deref() == Some(&sess.session_id) {
                            if ui
                                .button(RichText::new("Confirm Destructive Reset").color(AMBER))
                                .clicked()
                            {
                                if let (Some(ref store), Some(ref root)) =
                                    (&self.synapse.store, &self.synapse.service_root)
                                {
                                    let token = format!("CONFIRM_RESET:{}", sess.session_id);
                                    match store.reset_session_confirmed_guarded(
                                        root,
                                        &sess.session_id,
                                        &token,
                                    ) {
                                        Ok(_) => {
                                            self.synapse.confirm_reset_target = None;
                                            self.synapse.last_seen_event_seq = 0;
                                            self.synapse.error = None;
                                            self.synapse.request_refresh(ui.ctx());
                                        }
                                        Err(e) => self.synapse.error = Some(format!("{e:#}")),
                                    }
                                }
                            }
                            if ui.small_button("Cancel").clicked() {
                                self.synapse.confirm_reset_target = None;
                            }
                        } else if ui.small_button("Reset Session…").clicked() {
                            self.synapse.confirm_reset_target = Some(sess.session_id.clone());
                        }
                    }
                });

                if let Some(ref fault) = sess.fault_reason {
                    ui.colored_label(AMBER, format!("Service fault recorded: {fault}"));
                }
                if let Some(ref ipc) = self.synapse.ipc_status {
                    if ipc.watchdog_restarts > 0 {
                        ui.colored_label(
                            AMBER,
                            format!(
                                "Stream watchdog restarts: {} · reconnects: {}",
                                ipc.watchdog_restarts, ipc.stream_reconnects
                            ),
                        );
                    }
                }
                if let Some(ref err) = self.synapse.error {
                    ui.colored_label(AMBER, format!("Synapse status notice: {err}"));
                }
                ui.horizontal_wrapped(|ui| {
                    metric(
                        ui,
                        "Simulated Equity",
                        &format!("${:.2}", sess.mtm_equity_usd),
                        HEADS[5].2,
                    );
                    metric(
                        ui,
                        "Allocated Exposure",
                        &format!("${:.2}", sess.ledger.allocated_exposure()),
                        HEADS[3].2,
                    );
                    metric(
                        ui,
                        "Realized Net PnL (Sim)",
                        &format!("${:.4}", sess.ledger.realized_net_pnl_usd),
                        if sess.ledger.realized_net_pnl_usd >= rust_decimal::Decimal::ZERO {
                            EMERALD
                        } else {
                            AMBER
                        },
                    );
                    metric(
                        ui,
                        "Fees / Funding (Sim)",
                        &format!(
                            "${:.3} / ${:.3}",
                            sess.ledger.total_fees_usd, sess.ledger.total_funding_usd
                        ),
                        MUTED,
                    );
                    metric(
                        ui,
                        "Sim Open / Closed",
                        &format!(
                            "{} / {}",
                            sess.ledger.open_positions.len(),
                            sess.ledger.closed_trades.len()
                        ),
                        CYAN,
                    );
                });
                if let Some(ref brk) = sess.ledger.breaker_reason {
                    ui.colored_label(AMBER, format!("AEGIS Simulation Breaker: {brk}"));
                }
            }
            if !self.synapse.recent_events.is_empty() {
                ui.add_space(4.0);
                ui.label(
                    RichText::new("Persisted Synapse Nervous System Events")
                        .monospace()
                        .small()
                        .color(MUTED),
                );
                for ev in self.synapse.recent_events.iter().take(6) {
                    let col = HEADS[ev.head.index()].2;
                    ui.label(
                        RichText::new(format!(
                            "#{} [{}] {} · {:?} · {}",
                            ev.event_id,
                            ev.head.label(),
                            ev.correlation_id,
                            ev.provenance,
                            ev.payload.summary()
                        ))
                        .monospace()
                        .small()
                        .color(col),
                    );
                }
            }
        });
    }
    fn head_states(&self) -> [crate::leviathan_state::HeadState; 7] {
        use crate::leviathan_state::{HeadInputs, HeadState};
        let mut evidence: [HeadInputs; 7] = std::array::from_fn(|_| HeadInputs {
            source_available: self.snapshot.is_some(),
            waiting_for_data: true,
            ..Default::default()
        });
        if let Some(data) = &self.snapshot {
            evidence[0].observations_available = !data.signals.is_empty();
            evidence[1].observations_available = !data.signals.is_empty();
            evidence[2].observations_available =
                data.count("trade_context").is_some_and(|v| v.value > 0);
            evidence[3].observations_available = !data.risk_accounts.is_empty();
            evidence[3].blocked = data
                .risk_accounts
                .iter()
                .any(|v| v.breaker_reason.is_some());
            evidence[4].observations_available = !data.intents.is_empty() || !data.fills.is_empty();
            evidence[4].warning = data.intents.iter().any(|v| {
                matches!(
                    v.state.as_str(),
                    "submitted" | "unresolved" | "unknown" | "ambiguous"
                )
            });
        }
        evidence[4].faulted = self.error.is_some();
        evidence[0].job_running = self.hunter.running();
        evidence[0].research_result_available = self.hunter.report().is_some();
        evidence[0].faulted = self.hunter.error().is_some();
        if let Some(head) = self.diagnostics.running_head() {
            evidence[head].job_running = true;
        }
        if let Some(head) = self.diagnostics.report_head() {
            evidence[head].research_result_available = true;
        }
        if let Some(head) = self.diagnostics.error_head() {
            evidence[head].faulted = true;
        }
        if let Some(crate::diagnostics::DiagnosticReport::Aegis(r)) = self.diagnostics.report() {
            evidence[3].warning = !r.breaches.is_empty() || !r.unknowns.is_empty();
        }
        if let Some(head) = self.research.running_head() {
            evidence[head].job_running = true;
        }
        if let Some(head) = self.research.error_head() {
            evidence[head].faulted = true;
        }
        evidence[5].last_result_simulated = self.research.oracle_ready();
        evidence[6].last_result_simulated = self.research.genesis_ready();
        evidence.map(HeadState::classify)
    }
    fn active_jobs(&self) -> usize {
        usize::from(self.hunter.running())
            + usize::from(self.diagnostics.running_head().is_some())
            + usize::from(self.research.running_head().is_some())
    }
    fn command_bar(&mut self, ui: &mut egui::Ui, states: &[crate::leviathan_state::HeadState; 7]) {
        let drag = ui.interact(
            ui.max_rect(),
            ui.id().with("native-title-drag"),
            Sense::click_and_drag(),
        );
        if drag.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            let maximized = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        ui.horizontal(|ui| {
            // Miniature glowing amethyst Leviathan crest emblem.
            let (crest_rect, _) = ui.allocate_exact_size(Vec2::new(22.0, 24.0), Sense::hover());
            let cp = ui.painter_at(crest_rect);
            let cc = crest_rect.center();
            cp.circle_filled(cc, 9.0, Color32::from_rgba_unmultiplied(166, 98, 245, 38));
            cp.add(egui::Shape::convex_polygon(
                vec![
                    cc + Vec2::new(0.0, -9.5),
                    cc + Vec2::new(7.5, 0.0),
                    cc + Vec2::new(0.0, 9.5),
                    cc + Vec2::new(-7.5, 0.0),
                ],
                Color32::from_rgb(130, 76, 206),
                Stroke::new(1.1, Color32::from_rgb(220, 190, 255)),
            ));
            cp.circle_filled(cc, 2.2, Color32::from_rgb(245, 232, 255));

            ui.label(
                RichText::new("HYDRA")
                    .size(26.0)
                    .strong()
                    .color(Color32::from_rgb(214, 186, 255)),
            );
            ui.label(
                RichText::new("PROJECT  /  LEVIATHAN")
                    .size(15.0)
                    .color(Color32::from_rgb(196, 210, 228)),
            );
            ui.label(
                RichText::new(format!("v{}", env!("CARGO_PKG_VERSION")))
                    .monospace()
                    .small()
                    .color(MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .button("×")
                    .on_hover_text("Close cockpit; the independent engine receives no stop command")
                    .clicked()
                {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                if ui.button("□").on_hover_text("Maximize / restore").clicked() {
                    let value = ui.ctx().input(|i| i.viewport().maximized.unwrap_or(false));
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Maximized(!value));
                }
                if ui.button("—").on_hover_text("Minimize cockpit").clicked() {
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                }
                if ui
                    .selectable_label(self.show_graphics, "Graphics / Spatial")
                    .clicked()
                {
                    if self.spatial_prefs.mode
                        == crate::leviathan_spatial::PresentationMode::Spatial
                    {
                        let id = crate::leviathan_spatial::SpatialPanelId::Global(
                            crate::leviathan_spatial::GlobalPanelKind::Controls,
                        );
                        let is_open = self.spatial.panels.iter().any(|p| p.id == id && p.open);
                        if is_open {
                            self.spatial.close_panel(id);
                        } else {
                            self.spatial.open_exclusive_or_pinned(id);
                        }
                    } else {
                        self.show_graphics = !self.show_graphics;
                    }
                }
                if ui
                    .button("Reset Cam")
                    .on_hover_text(
                        "Reset 3D camera orbit, pan, zoom & focused view to Sovereign Overview",
                    )
                    .clicked()
                {
                    self.active_head_orbit = None;
                    self.orbit = crate::leviathan_3d_math::OrbitState::overview();
                    self.orbit.auto_orbit = self.spatial_prefs.cinematic_orbit;
                    if matches!(self.workspace, Workspace::Head(_)) {
                        self.workspace = Workspace::Overview;
                    }
                }
                let is_spatial =
                    self.spatial_prefs.mode == crate::leviathan_spatial::PresentationMode::Spatial;
                if ui
                    .selectable_label(
                        is_spatial,
                        RichText::new(self.spatial_prefs.mode.label())
                            .monospace()
                            .size(10.5)
                            .strong()
                            .color(if is_spatial { CYAN } else { AMETHYST }),
                    )
                    .on_hover_text(
                        "Switch between SPATIAL holographic sanctuary and CLASSIC docked workspace",
                    )
                    .clicked()
                {
                    self.spatial_prefs.mode = if is_spatial {
                        crate::leviathan_spatial::PresentationMode::Classic
                    } else {
                        crate::leviathan_spatial::PresentationMode::Spatial
                    };
                    self.spatial_prefs.save_default();
                }
                if ui
                    .button(if self.fullscreen {
                        "Windowed"
                    } else {
                        "Fullscreen"
                    })
                    .clicked()
                {
                    self.fullscreen = !self.fullscreen;
                    ui.ctx()
                        .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
                }
                ui.label(
                    RichText::new(chrono::Local::now().format("%H:%M:%S").to_string())
                        .monospace()
                        .color(Color32::from_rgb(168, 174, 202)),
                );
            });
        });
        ui.horizontal_wrapped(|ui| {
            pill(
                ui,
                &format!("NET: {}", self.selected_network.label()),
                if self.selected_network.is_testnet() {
                    CYAN
                } else {
                    Color32::from_rgb(245, 194, 92)
                },
            );
            let mode = self.treasury.mode();
            pill(
                ui,
                &format!("MODE: {}", mode.label()),
                crate::treasury_ui::mode_color(mode),
            );
            if self.treasury.is_venue_verified() {
                pill(ui, "TREASURY VERIFIED", EMERALD);
            } else if self.treasury.is_wallet_configured() {
                pill(ui, "WALLET VAULTED", AMETHYST);
            } else {
                pill(ui, "TREASURY UNCONFIGURED", AMBER);
            }
            pill(ui, "READ ONLY / LOCAL RESEARCH", CYAN);
            if let Some(ref ipc) = self.engine_ipc_state {
                let txt = format!(
                    "ENGINE IPC: {} · POS {} · STOPS {}",
                    ipc.mode,
                    ipc.open_positions,
                    if ipc.protective_stops_verified {
                        "OK"
                    } else {
                        "UNVERIFIED"
                    }
                );
                let col = if ipc.emergency_suspended {
                    Color32::from_rgb(247, 95, 105)
                } else if ipc.ok {
                    EMERALD
                } else {
                    AMBER
                };
                pill(ui, &txt, col);
            } else {
                pill(ui, "ENGINE IPC OFFLINE", AMBER);
            }
            if self.loading {
                pill(ui, "READING LOCAL HISTORY", MUTED);
            } else if self.snapshot.is_some() {
                pill(ui, "HISTORY AVAILABLE", EMERALD);
            } else {
                pill(ui, "NO LOCAL HISTORY", MUTED);
            }
            if self.wgpu_atmosphere {
                pill(ui, "WGPU 3D PBR", AMETHYST);
            } else if self.renderer.starts_with("WGPU") {
                pill(ui, "WGPU", AMETHYST);
            } else {
                pill(ui, "GLOW", Color32::from_rgb(156, 166, 204));
            }
            if self.active_jobs() > 0 {
                pill(
                    ui,
                    &format!("{} LOCAL JOBS", self.active_jobs()),
                    Color32::from_rgb(198, 156, 255),
                );
            }
            let alerts = states.iter().filter(|s| s.is_alert()).count();
            if alerts > 0 {
                pill(ui, &format!("{alerts} HEAD ALERTS"), AMBER);
            }
            if ui
                .selectable_label(
                    self.workspace == Workspace::Treasury,
                    RichText::new("LEVIATHAN TREASURY")
                        .monospace()
                        .size(10.0)
                        .strong()
                        .color(Color32::from_rgb(245, 194, 92)),
                )
                .on_hover_text("Open dedicated wallet settings, The Offering, portfolio & operational modes (Alt+T)")
                .clicked()
            {
                self.open_workspace(Workspace::Treasury);
            }
            let update_btn_text = if let Some(tag) = self.evolution.update_available_tag() {
                format!("UPDATE: {tag}")
            } else if self.evolution.is_busy() {
                "CHECKING UPDATES…".into()
            } else {
                "CHECK FOR UPDATES".into()
            };
            let update_btn_col = if self.evolution.update_available_tag().is_some() {
                EMERALD
            } else {
                HEADS[6].2
            };
            if ui
                .button(
                    RichText::new(update_btn_text)
                        .monospace()
                        .size(10.0)
                        .strong()
                        .color(update_btn_col),
                )
                .on_hover_text(
                    "Check GitHub Releases & open LEVIATHAN EVOLUTION native update manager (Alt+U)",
                )
                .clicked()
            {
                self.open_workspace(Workspace::Evolution);
                self.evolution.trigger_check(ui.ctx());
                self.research_changed_at[6] = Some(Instant::now());
            }
            if self.treasury.is_suspended() {
                if ui
                    .button(
                        RichText::new("SUSPENDED")
                            .monospace()
                            .size(10.0)
                            .strong()
                            .color(Color32::from_rgb(247, 95, 105)),
                    )
                    .on_hover_text("Emergency suspension active. Open Leviathan Treasury to inspect or clear.")
                    .clicked()
                {
                    self.workspace = Workspace::Treasury;
                    self.target_details_height = self.target_details_height.max(460.0);
                }
            } else if ui
                .button(
                    RichText::new("EMERGENCY SUSPEND")
                        .monospace()
                        .size(10.0)
                        .strong()
                        .color(Color32::from_rgb(247, 95, 105)),
                )
                .on_hover_text("Immediately latch SUSPENDED mode and block all new trading activity")
                .clicked()
            {
                self.pending_auto_activate = None;
                self.treasury
                    .trigger_emergency_suspension("Command bar emergency suspension");
                self.send_engine_ipc_command(
                    crate::engine_ipc::EngineControlCommand::EmergencySuspend {
                        reason: "Command bar emergency suspension".into(),
                    },
                );
            }
            if let Some(ref frame) = self.displayed_frame_summary {
                #[cfg(feature = "desktop-wgpu")]
                let gpu_suffix = self
                    .gpu_timing
                    .as_ref()
                    .and_then(|g| g.latest_ms())
                    .map(|ms| format!("  •  {ms:.2} ms GPU"))
                    .unwrap_or_default();
                #[cfg(not(feature = "desktop-wgpu"))]
                let gpu_suffix = String::new();
                ui.label(
                    RichText::new(format!(
                        "UI {:.1}/s  •  cpu {:.2} ms{}",
                        frame.observed_updates_per_second, frame.ui_build_p50_ms, gpu_suffix
                    ))
                    .monospace()
                    .small()
                    .color(MUTED),
                )
                .on_hover_text("UI updates per elapsed second, median UI-build CPU duration, and measured 3D WGPU render pass duration (when hardware timestamp queries are available).");
            }
        });
        if ui.available_width() < 1480.0 {
            ui.horizontal_wrapped(|ui| {
                for (index, (name, _, color)) in HEADS.iter().enumerate() {
                    if ui
                        .selectable_label(
                            self.workspace == Workspace::Head(index),
                            RichText::new(*name).small().color(*color),
                        )
                        .clicked()
                    {
                        self.workspace = Workspace::Head(index);
                    }
                }
            });
        }
    }
    fn intelligence_region(
        &mut self,
        ui: &mut egui::Ui,
        states: &[crate::leviathan_state::HeadState; 7],
    ) -> Option<usize> {
        let mut rail_hovered = None;
        section_title(ui, "INTELLIGENCE", Color32::from_rgb(184, 152, 238));
        ui.label(
            RichText::new("SEVEN HEADS / ONE ORGANISM")
                .monospace()
                .small()
                .color(MUTED),
        );
        ui.add_space(6.0);
        for (index, (name, description, color)) in HEADS.iter().enumerate() {
            let selected = self.workspace == Workspace::Head(index);
            let is_alert = states[index].is_alert();
            let is_active = states[index] == crate::leviathan_state::HeadState::Researching;
            let bar_color = if is_alert { AMBER } else { *color };
            let card_fill = if selected {
                Color32::from_rgb(21, 18, 38)
            } else if self.hovered_head == Some(index) {
                Color32::from_rgb(16, 17, 32)
            } else {
                Color32::from_rgb(11, 13, 24)
            };
            let stroke_col = if selected {
                bar_color.gamma_multiply(0.65)
            } else if is_alert {
                AMBER.gamma_multiply(0.55)
            } else {
                Color32::from_rgb(36, 32, 58)
            };
            let frame_resp = egui::Frame::new()
                .fill(card_fill)
                .stroke(Stroke::new(if selected { 1.2 } else { 0.8 }, stroke_col))
                .corner_radius(5)
                .inner_margin(egui::Margin {
                    left: 10,
                    right: 8,
                    top: 6,
                    bottom: 6,
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(*name)
                                .monospace()
                                .strong()
                                .size(12.0)
                                .color(*color),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let dot_color = if is_alert {
                                AMBER
                            } else if is_active {
                                *color
                            } else {
                                Color32::from_rgb(86, 94, 124)
                            };
                            let (dot_rect, _) =
                                ui.allocate_exact_size(Vec2::new(6.0, 6.0), Sense::hover());
                            ui.painter()
                                .circle_filled(dot_rect.center(), 3.0, dot_color);
                        });
                    });
                    ui.label(
                        RichText::new(states[index].label())
                            .monospace()
                            .size(9.5)
                            .color(if is_alert {
                                AMBER
                            } else if is_active {
                                Color32::from_rgb(225, 236, 250)
                            } else {
                                MUTED
                            }),
                    );
                    ui.label(
                        RichText::new(*description)
                            .size(10.5)
                            .color(Color32::from_rgb(108, 118, 148)),
                    );
                });
            let rect = frame_resp.response.rect;
            // Vertical activation strip on left edge of card.
            let strip = egui::Rect::from_min_max(
                rect.left_top() + Vec2::new(1.0, 3.0),
                Pos2::new(rect.left() + 3.5, rect.bottom() - 3.0),
            );
            ui.painter().rect_filled(
                strip,
                1.5,
                if selected || is_active || is_alert || self.hovered_head == Some(index) {
                    bar_color
                } else {
                    bar_color.gamma_multiply(0.35)
                },
            );
            let click_resp = ui.interact(
                rect,
                ui.id().with(("intel-head-card", index)),
                Sense::click(),
            );
            if click_resp.hovered() {
                rail_hovered = Some(index);
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if click_resp.clicked() {
                self.workspace = Workspace::Head(index);
            }
            click_resp.on_hover_text(states[index].detail());
            ui.add_space(4.0);
        }

        ui.add_space(4.0);
        ui.separator();
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(0.8, Color32::from_rgb(38, 34, 62)))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(r) = self.hunter.report() {
                    ui.label(
                        RichText::new("RESEARCH WATCHLIST")
                            .monospace()
                            .small()
                            .color(CYAN),
                    );
                    ui.label(if r.watchlist.is_empty() {
                        "No assets selected".into()
                    } else {
                        r.watchlist.join(" · ")
                    });
                    ui.label(
                        RichText::new(format!("{} supplied observations", r.ranked.len()))
                            .small()
                            .color(MUTED),
                    );
                } else {
                    ui.label(
                        RichText::new("RESEARCH SNAPSHOT")
                            .monospace()
                            .size(10.0)
                            .color(Color32::from_rgb(138, 152, 186)),
                    );
                    ui.label(
                        RichText::new("Market snapshot not loaded")
                            .small()
                            .color(MUTED),
                    );
                }
                if let Some(crate::diagnostics::DiagnosticReport::Cognition(r)) =
                    self.diagnostics.report()
                {
                    ui.label(
                        RichText::new(format!(
                            "Shadow research: {} supplied samples",
                            r.supplied_samples
                        ))
                        .small()
                        .color(HEADS[2].2),
                    );
                }
            });
        ui.add_space(8.0);
        nav(
            ui,
            &mut self.workspace,
            Workspace::Treasury,
            "LEVIATHAN TREASURY",
            Color32::from_rgb(245, 194, 92),
        );
        nav(
            ui,
            &mut self.workspace,
            Workspace::Evolution,
            "LEVIATHAN EVOLUTION",
            HEADS[6].2,
        );
        nav(
            ui,
            &mut self.workspace,
            Workspace::Overview,
            "COMMAND OVERVIEW",
            TEXT,
        );
        nav(
            ui,
            &mut self.workspace,
            Workspace::BlackBox,
            "EVENT TIMELINE",
            TEXT,
        );
        nav(
            ui,
            &mut self.workspace,
            Workspace::Source,
            "SOURCE / CONNECTION",
            TEXT,
        );
        rail_hovered
    }
    fn protection_region(&mut self, ui: &mut egui::Ui) {
        section_title(ui, "PROTECTION / EXECUTION", EMERALD);
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 18, 14))
            .stroke(Stroke::new(1.0, AMBER.gamma_multiply(0.45)))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(if self.treasury.is_suspended() {
                        "SUSPENDED · NEW TRADING BLOCKED"
                    } else {
                        "READINESS NOT CERTIFIED"
                    })
                    .monospace()
                    .size(10.5)
                    .strong()
                    .color(if self.treasury.is_suspended() {
                        Color32::from_rgb(247, 95, 105)
                    } else {
                        AMBER
                    }),
                );
                ui.label(
                    RichText::new(
                        "Autonomous live execution stays gated until settlement, recovery & IPC certification pass.",
                    )
                    .small()
                    .color(Color32::from_rgb(184, 174, 160)),
                );
            });
        ui.add_space(8.0);
        section_title(ui, "TREASURY & COLLATERAL", Color32::from_rgb(245, 194, 92));
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(0.8, Color32::from_rgb(56, 44, 78)))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some(p) = self.treasury.profile() {
                    ui.label(
                        RichText::new(format!(
                            "Wallet: {}",
                            crate::treasury::mask_address(&p.dedicated_wallet_address)
                        ))
                        .monospace()
                        .small(),
                    );
                    if let Some(v) = self.treasury.verification() {
                        ui.label(
                            RichText::new(format!(
                                "Equity: ${:.2} · Collateral: ${:.2}",
                                v.account_equity_usd, v.withdrawable_collateral_usd
                            ))
                            .monospace()
                            .small()
                            .color(EMERALD),
                        );
                    } else {
                        ui.label(
                            RichText::new("Collateral: unavailable (verify on Hyperliquid)")
                                .small()
                                .color(MUTED),
                        );
                    }
                } else {
                    ui.label(
                        RichText::new("No dedicated wallet configured. Complete The Offering.")
                            .small()
                            .color(MUTED),
                    );
                }
                ui.add_space(4.0);
                if ui.small_button("Open Leviathan Treasury").clicked() {
                    self.workspace = Workspace::Treasury;
                    self.target_details_height = self.target_details_height.max(460.0);
                }
            });
        ui.add_space(10.0);
        section_title(ui, "OBSERVED LOCAL EVIDENCE", HEADS[4].2);
        ui.add_space(4.0);
        if let Some(data) = &self.snapshot {
            let pos_val = data.positions.len().to_string();
            let intent_val = data.intents.len().to_string();
            let fills_val = count_text(data, "ledger_fills");
            let scope_val = if data.risk_accounts.is_empty() {
                "unavailable".to_string()
            } else {
                format!("{} bound", data.risk_accounts.len())
            };
            ui.columns(2, |cols| {
                mini_stat(&mut cols[0], "POSITIONS", &pos_val, EMERALD);
                mini_stat(&mut cols[1], "INTENTS", &intent_val, CYAN);
            });
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                mini_stat(&mut cols[0], "LEDGER FILLS", &fills_val, HEADS[4].2);
                mini_stat(&mut cols[1], "ACCOUNT SCOPE", &scope_val, AMETHYST);
            });
            for account in data.risk_accounts.iter().take(3) {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(
                        0.9,
                        if account.breaker_reason.is_some() {
                            AMBER.gamma_multiply(0.6)
                        } else {
                            Color32::from_rgb(38, 34, 62)
                        },
                    ))
                    .corner_radius(5)
                    .inner_margin(7)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new("RECORDED ACCOUNT SCOPE")
                                .monospace()
                                .size(9.5)
                                .color(MUTED),
                        );
                        ui.monospace(&account.account);
                        ui.label(format!(
                            "{}{} active reservations",
                            account.active_reservations.value,
                            if account.active_reservations.capped {
                                "+"
                            } else {
                                ""
                            }
                        ));
                        ui.label(format!(
                            "Reserved notional: {}",
                            account.reserved_notional.as_deref().unwrap_or("unknown")
                        ));
                        if let Some(reason) = &account.breaker_reason {
                            ui.colored_label(AMBER, format!("BREAKER: {reason}"));
                        }
                    });
            }
            for intent in data.intents.iter().take(4) {
                let state =
                    crate::leviathan_state::LifecycleEvidence::from_recorded_status(&intent.state);
                ui.add_space(4.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(12, 14, 25))
                    .stroke(Stroke::new(0.8, Color32::from_rgb(36, 36, 62)))
                    .corner_radius(4)
                    .inner_margin(6)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(format!("{} / {}", intent.symbol, intent.state))
                                .monospace()
                                .small(),
                        );
                        ui.label(RichText::new(state.label()).small().color(MUTED));
                    });
            }
        } else {
            egui::Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(0.8, Color32::from_rgb(36, 34, 58)))
                .corner_radius(5)
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(
                            "Portfolio, reservations and execution evidence unavailable.",
                        )
                        .small()
                        .color(MUTED),
                    );
                });
        }
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("Portfolio / positions").clicked() {
                self.workspace = Workspace::Positions;
            }
            if ui.button("Risk diagnostics").clicked() {
                self.workspace = Workspace::Head(3);
            }
        });
        ui.add_space(6.0);
        ui.separator();
        ui.add_space(4.0);
        section_title(ui, "SOURCE FRESHNESS", Color32::from_rgb(186, 168, 224));
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(0.8, Color32::from_rgb(38, 34, 62)))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let dot_col = if self.error.is_some() {
                        AMBER
                    } else if self.last_received.is_some() {
                        EMERALD
                    } else {
                        MUTED
                    };
                    let (r, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.2, dot_col);
                    if let Some(last) = self.last_received {
                        ui.label(
                            RichText::new(format!(
                                "Local read {:.1}s ago",
                                last.elapsed().as_secs_f32()
                            ))
                            .monospace()
                            .small(),
                        );
                    } else {
                        ui.label(
                            RichText::new("No successful local read")
                                .small()
                                .color(MUTED),
                        );
                    }
                });
                ui.label(
                    RichText::new(
                        "A database read is not an engine heartbeat or current exchange state.",
                    )
                    .small()
                    .color(MUTED),
                );
            });
        if self.error.is_some() {
            ui.add_space(4.0);
            ui.colored_label(AMBER, "Local source unavailable / read failed");
            if ui.button("Inspect source details").clicked() {
                self.workspace = Workspace::Source;
            }
        }
        for head in [5, 6] {
            if let Some(brief) = self.research.brief(head) {
                ui.add_space(6.0);
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(0.8, HEADS[head].2.gamma_multiply(0.4)))
                    .corner_radius(5)
                    .inner_margin(7)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(
                            RichText::new(HEADS[head].0)
                                .monospace()
                                .strong()
                                .color(HEADS[head].2),
                        );
                        ui.label(RichText::new(brief).small().color(MUTED));
                    });
            }
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        section_title(ui, "ENERGY SIGNAL KEY", AMETHYST);
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(0.8, Color32::from_rgb(38, 34, 62)))
            .corner_radius(5)
            .inner_margin(8)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (col, label, desc) in [
                    (CYAN, "COLORED STREAM", "Active local research job"),
                    (
                        Color32::from_rgb(186, 182, 214),
                        "SILVER PIPS",
                        "Local history snapshot delta",
                    ),
                    (AMBER, "AMBER BARRIER", "Warning, blocked or faulted"),
                    (AMETHYST, "HEART PULSE", "Idle decorative organism life"),
                ] {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(7.0, 7.0), Sense::hover());
                        ui.painter().circle_filled(r.center(), 3.0, col);
                        ui.label(RichText::new(label).monospace().size(9.5).color(col));
                    });
                    ui.label(RichText::new(desc).small().color(MUTED));
                    ui.add_space(3.0);
                }
            });
    }
    fn graphics_controls(&mut self, ui: &mut egui::Ui) {
        use crate::leviathan_scene::SceneQuality;
        ui.horizontal_wrapped(|ui| {
            ui.strong("PRESENTATION");
            egui::ComboBox::from_id_salt("scene-quality")
                .selected_text(format!("{:?}", self.quality))
                .show_ui(ui, |ui| {
                    for q in [
                        SceneQuality::Low,
                        SceneQuality::Medium,
                        SceneQuality::High,
                        SceneQuality::Ultra,
                        SceneQuality::Cinematic,
                    ] {
                        if ui
                            .selectable_value(&mut self.quality, q, format!("{q:?}"))
                            .clicked()
                        {
                            self.effective_quality = q;
                        }
                    }
                });
            ui.checkbox(&mut self.adaptive_lod, "Adaptive LOD");
            ui.checkbox(&mut self.camera_focus_enabled, "3D Camera Focus");
            if ui
                .checkbox(&mut self.reduced_motion, "Reduced motion")
                .changed()
            {
                self.frame_stats.clear();
                self.displayed_frame_summary = None;
                self.last_performance_sample = None;
            }
            ui.checkbox(&mut self.animate_updates, "Event energy");
            egui::ComboBox::from_id_salt("frame-cadence")
                .selected_text(format!("{} updates/s target", self.frame_limit))
                .show_ui(ui, |ui| {
                    for fps in [15, 30, 60, 120, 144] {
                        if ui
                            .selectable_value(
                                &mut self.frame_limit,
                                fps,
                                format!("{fps} updates/s"),
                            )
                            .clicked()
                        {
                            self.frame_stats.clear();
                            self.displayed_frame_summary = None;
                            self.last_performance_sample = None;
                        }
                    }
                });
            if ui
                .button(if self.borderless {
                    "Use window frame"
                } else {
                    "Use borderless window"
                })
                .clicked()
            {
                self.borderless = !self.borderless;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Decorations(!self.borderless));
            }
            if ui.button("Close graphics options").clicked() {
                self.show_graphics = false;
            }
        });
        let mut prefs_changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Interface Mode:").small().color(TEXT));
            for m in [
                crate::leviathan_spatial::PresentationMode::Spatial,
                crate::leviathan_spatial::PresentationMode::Classic,
            ] {
                if ui
                    .selectable_label(self.spatial_prefs.mode == m, m.label())
                    .clicked()
                {
                    self.spatial_prefs.mode = m;
                    prefs_changed = true;
                }
            }
            if ui
                .checkbox(
                    &mut self.spatial_prefs.cinematic_orbit,
                    "Cinematic Auto-Orbit",
                )
                .changed()
            {
                self.orbit.auto_orbit = self.spatial_prefs.cinematic_orbit;
                prefs_changed = true;
            }
            if ui.small_button("Reset Camera & Spatial Layout").clicked() {
                self.reset_spatial_and_camera();
            }
        });
        ui.horizontal_wrapped(|ui| {
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.spatial_intensity, 0.2..=1.5)
                        .text("Spatial Intensity"),
                )
                .changed();
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.panel_opacity, 0.55..=0.98)
                        .text("Panel Opacity"),
                )
                .changed();
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.attention_intensity, 0.0..=1.5)
                        .text("Creature Attention"),
                )
                .changed();
        });
        ui.horizontal_wrapped(|ui| {
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.body_responsiveness, 0.0..=1.5)
                        .text("Body Response"),
                )
                .changed();
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.camera_sensitivity, 0.3..=2.2)
                        .text("Orbit Sensitivity"),
                )
                .changed();
            prefs_changed |= ui
                .add(
                    egui::Slider::new(&mut self.spatial_prefs.animation_intensity, 0.0..=1.5)
                        .text("Animation"),
                )
                .changed();
        });
        if prefs_changed {
            self.spatial_prefs.save_default();
        }
        ui.label(RichText::new(&self.renderer).small().color(MUTED));
        ui.label(RichText::new("Idle breathing/atmosphere are decorative. Colored energy = actual local research; silver pips = recorded-history changes. Neither proves a live engine link.").small().color(MUTED));
        if let Some(ref s) = self.displayed_frame_summary {
            #[cfg(feature = "desktop-wgpu")]
            let gpu_str = self
                .gpu_timing
                .as_ref()
                .and_then(|g| g.latest_ms())
                .map(|ms| format!("GPU pass {ms:.2} ms"))
                .unwrap_or_else(|| "GPU timing unavailable".to_string());
            #[cfg(not(feature = "desktop-wgpu"))]
            let gpu_str = "GPU timing unavailable".to_string();
            ui.label(format!(
                "Observed {} UI samples · update interval p50 {:.2} / p95 {:.2} / p99 {:.2} / max {:.2} ms · UI-build CPU p50 {:.2} / p95 {:.2} ms · Effective LOD: {:?} ({}) · {}",
                s.samples,
                s.cadence_p50_ms,
                s.cadence_p95_ms,
                s.cadence_p99_ms,
                s.cadence_max_ms,
                s.ui_build_p50_ms,
                s.ui_build_p95_ms,
                self.effective_quality,
                if self.adaptive_lod { "adaptive" } else { "locked" },
                gpu_str
            ));
        }
        ui.separator();
    }
}

impl Drop for Cockpit {
    fn drop(&mut self) {
        self.stop_workers.store(true, Ordering::Relaxed);
    }
}

impl eframe::App for Cockpit {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let frame_start = Instant::now();
        let frame_number = ui.ctx().cumulative_frame_nr();
        // Keyboard focus may belong to a capture tool or a neighboring window
        // while the cockpit still needs to animate at its configured pace.
        let minimized = ui.input(|input| input.viewport().minimized == Some(true));
        if self.minimized != minimized {
            self.minimized = minimized;
            self.last_frame = None;
            self.frame_stats.clear();
            self.displayed_frame_summary = None;
        }
        let new_frame = self.last_frame_number.replace(frame_number) != Some(frame_number);
        let cadence = if new_frame && !minimized {
            self.last_frame
                .replace(frame_start)
                .map(|last| frame_start.saturating_duration_since(last))
        } else {
            None
        };
        if let Some(index) = self.diagnostics.poll(ui.ctx()) {
            self.research_changed_at[index] = Some(frame_start);
        }
        if self.hunter.poll(ui.ctx()) {
            self.research_changed_at[0] = Some(frame_start);
        }
        if let Some(index) = self.research.poll(ui.ctx()) {
            self.research_changed_at[index] = Some(frame_start);
            let now_ms = chrono::Utc::now().timestamp_millis();
            if index == 5 {
                if let Some((strategy, net_return_pct, max_drawdown_pct, trades)) =
                    self.research.latest_oracle_summary()
                {
                    let seq = self.synapse.last_seen_event_seq.saturating_add(1);
                    self.synapse.last_seen_event_seq = seq;
                    self.synapse.recent_events.insert(
                        0,
                        crate::synapse_bus::SynapseEvent {
                            schema_version: crate::synapse_bus::SYNAPSE_SCHEMA_VERSION,
                            event_id: seq,
                            session_id: None,
                            correlation_id: format!("oracle-ui-{seq}"),
                            timestamp_ms: now_ms,
                            head: crate::synapse_bus::HeadId::Oracle,
                            provenance: crate::synapse_bus::DataProvenance::HistoricalValidation,
                            payload: crate::synapse_bus::SynapsePayload::OracleValidation {
                                strategy,
                                net_return_pct,
                                max_drawdown_pct,
                                trades,
                            },
                        },
                    );
                    self.synapse.recent_events.truncate(24);
                }
            } else if index == 6 {
                if let Some((generation, pareto_size, best_score)) =
                    self.research.latest_genesis_summary()
                {
                    let seq = self.synapse.last_seen_event_seq.saturating_add(1);
                    self.synapse.last_seen_event_seq = seq;
                    self.synapse.recent_events.insert(
                        0,
                        crate::synapse_bus::SynapseEvent {
                            schema_version: crate::synapse_bus::SYNAPSE_SCHEMA_VERSION,
                            event_id: seq,
                            session_id: None,
                            correlation_id: format!("genesis-ui-{seq}"),
                            timestamp_ms: now_ms,
                            head: crate::synapse_bus::HeadId::Genesis,
                            provenance: crate::synapse_bus::DataProvenance::EvolutionProposal,
                            payload: crate::synapse_bus::SynapsePayload::GenesisProposal {
                                generation,
                                pareto_size,
                                best_score,
                            },
                        },
                    );
                    self.synapse.recent_events.truncate(24);
                }
            }
        }
        let treasury_events = self.treasury.poll(ui.ctx());
        if treasury_events.offering_illuminated {
            self.offering_pulse_at = Some(frame_start);
            self.maybe_auto_propose_limits(false);
        }
        if treasury_events.emergency_suspended {
            self.send_engine_ipc_command(
                crate::engine_ipc::EngineControlCommand::EmergencySuspend {
                    reason: "Treasury workspace emergency suspension".into(),
                },
            );
        }
        self.poll_engine_ipc(frame_start, false);
        self.poll_autonomy_jobs(frame_start, ui);
        let evolution_visible = match self.spatial_prefs.mode {
            crate::leviathan_spatial::PresentationMode::Classic => {
                self.workspace == Workspace::Evolution
            }
            crate::leviathan_spatial::PresentationMode::Spatial => self
                .spatial
                .panel_body_is_open(Self::workspace_to_spatial_id(Workspace::Evolution)),
        };
        let evo_events = self.evolution.poll(ui.ctx(), evolution_visible);
        if evo_events.genesis_pulse {
            self.research_changed_at[6] = Some(frame_start);
        }
        self.synapse
            .poll(ui.ctx(), frame_start, &mut self.research_changed_at);
        if ui
            .ctx()
            .input(|i| i.modifiers.alt && i.key_pressed(egui::Key::T))
        {
            self.open_workspace(Workspace::Treasury);
        }
        if ui
            .ctx()
            .input(|i| i.modifiers.alt && i.key_pressed(egui::Key::U))
        {
            self.open_workspace(Workspace::Evolution);
        }
        for (index, key) in [
            egui::Key::Num1,
            egui::Key::Num2,
            egui::Key::Num3,
            egui::Key::Num4,
            egui::Key::Num5,
            egui::Key::Num6,
            egui::Key::Num7,
        ]
        .iter()
        .enumerate()
        {
            if ui.ctx().input(|i| i.modifiers.alt && i.key_pressed(*key)) {
                self.open_workspace(Workspace::Head(index));
            }
        }
        self.receive();
        if !self.paused && !self.loading && self.last_request.elapsed() >= Duration::from_secs(1) {
            self.refresh();
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::F11)) {
            self.fullscreen = !self.fullscreen;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        if ui.ctx().input(|i| i.key_pressed(egui::Key::Escape)) {
            self.open_workspace(Workspace::Overview);
            if self.spatial_prefs.mode == crate::leviathan_spatial::PresentationMode::Spatial {
                self.spatial.close_all_unpinned();
            }
        }
        if new_frame {
            self.details_height = if self.reduced_motion
                || (self.details_height - self.target_details_height).abs() <= 0.5
            {
                self.target_details_height
            } else {
                drawer_animation_step(
                    self.details_height,
                    self.target_details_height,
                    ui.input(|input| input.unstable_dt),
                )
            };
        }
        let states = self.head_states();
        let details_accent = match self.workspace {
            Workspace::Head(i) => HEADS[i].2,
            Workspace::Treasury => Color32::from_rgb(245, 194, 92),
            Workspace::Evolution => HEADS[6].2,
            Workspace::Positions => EMERALD,
            Workspace::BlackBox => CYAN,
            Workspace::Source => AMBER,
            Workspace::Overview => AMETHYST,
        };
        let is_spatial_mode =
            self.spatial_prefs.mode == crate::leviathan_spatial::PresentationMode::Spatial;
        let pointer_now = ui.input(|i| i.pointer.hover_pos());
        let pointer_over_blocker =
            pointer_now.is_some_and(|pt| self.spatial_blocker_rects.iter().any(|r| r.contains(pt)));
        let mut next_hovered_head = None;
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(BG).inner_margin(8))
            .show(ui, |ui| {
                let plan = if is_spatial_mode {
                    crate::leviathan_layout::UnifiedLayout::for_spatial_rect(ui.max_rect())
                } else {
                    crate::leviathan_layout::UnifiedLayout::for_rect(
                        ui.max_rect(),
                        self.details_height,
                    )
                };
                region(ui, plan.command, "command", None, |ui| {
                    self.command_bar(ui, &states);
                });
                if let Some(rect) = plan.left {
                    region(ui, rect, "intelligence", Some(AMETHYST), |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("intelligence-scroll")
                            .show(ui, |ui| {
                                if let Some(h) = self.intelligence_region(ui, &states) {
                                    next_hovered_head = Some(h);
                                }
                            });
                    });
                }
                if let Some(rect) = plan.right {
                    region(ui, rect, "protection", Some(EMERALD), |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt("protection-scroll")
                            .show(ui, |ui| self.protection_region(ui));
                    });
                }
                region(ui, plan.canvas, "leviathan", None, |ui| {
                    let heads = std::array::from_fn(|index| {
                        let running = if index == 0 {
                            self.hunter.running()
                        } else if index == 6 {
                            self.research.running_head() == Some(6) || self.evolution.is_busy()
                        } else {
                            self.diagnostics.running_head() == Some(index)
                                || self.research.running_head() == Some(index)
                        };
                        let age = self.research_changed_at[index]
                            .map(|at| frame_start.saturating_duration_since(at));
                        let pulse = if self.animate_updates {
                            crate::leviathan_state::event_pulse(age, self.reduced_motion)
                        } else {
                            0.0
                        };
                        crate::leviathan_scene::HeadPresentation {
                            name: HEADS[index].0,
                            status: states[index].label(),
                            accent: if states[index]
                                == crate::leviathan_state::HeadState::Faulted
                            {
                                Color32::from_rgb(255, 90, 119)
                            } else {
                                HEADS[index].2
                            },
                            observation: if self.animate_updates {
                                crate::leviathan_state::event_pulse(
                                    self.changed_at[index]
                                        .map(|at| frame_start.saturating_duration_since(at)),
                                    self.reduced_motion,
                                )
                            } else {
                                0.0
                            },
                            activity: if self.reduced_motion || !self.animate_updates {
                                0.0
                            } else {
                                pulse.max(if running { 0.65 } else { 0.0 })
                            },
                            warning: states[index].is_alert(),
                        }
                    });
                    let op_mode = self.treasury.mode();
                    let offering_pulse = if self.reduced_motion {
                        0.0
                    } else {
                        self.offering_pulse_at
                            .map(|at| {
                                (1.0 - frame_start.saturating_duration_since(at).as_secs_f32()
                                    / 4.5)
                                    .clamp(0.0, 1.0)
                            })
                            .unwrap_or(0.0)
                    };
                    let offering_glow = if self.treasury.is_suspended() {
                        0.0
                    } else if self.treasury.is_venue_verified() {
                        offering_pulse.max(0.55)
                    } else if self.treasury.is_wallet_configured() {
                        offering_pulse.max(0.28)
                    } else {
                        0.0
                    };
                    let heart = if self.treasury.is_suspended() {
                        "SUSPENDED / ALL NEW TRADING BLOCKED"
                    } else if self.active_jobs() > 0 {
                        "LOCAL RESEARCH / ENGINE LINK UNVERIFIED"
                    } else if self.engine_ipc_state.as_ref().is_some_and(|state| state.pilot_active) {
                        "SUPERVISED SESSION ACTIVE"
                    } else if self.treasury.is_venue_verified() {
                        "TREASURY VERIFIED / REVIEW ACTIVATION READINESS"
                    } else if self.snapshot.is_some() {
                        "LOCAL HISTORY / EXECUTION READINESS UNVERIFIED"
                    } else {
                        "WAITING FOR DATA / ENGINE LINK UNVERIFIED"
                    };
                    let elapsed_s = self.started.elapsed().as_secs_f32();
                    let dt = (elapsed_s - self.last_camera_time).clamp(0.001, 0.1);
                    self.last_camera_time = elapsed_s;
                    let selected_head = match self.workspace {
                        Workspace::Head(i) => Some(i),
                        _ => None,
                    };
                    let focus_head = if self.camera_focus_enabled {
                        self.active_head_orbit.or(selected_head)
                    } else {
                        None
                    };
                    let canvas_aspect =
                        (ui.available_width() / ui.available_height().max(1.0)).clamp(0.25, 8.0);
                    let open_panel_anchors = if is_spatial_mode {
                        self.spatial.open_head_anchors()
                    } else {
                        [None; 7]
                    };
                    let head_activity = std::array::from_fn(|i| heads[i].activity);
                    let head_warning = std::array::from_fn(|i| heads[i].warning);
                    let awareness_cfg = crate::leviathan_awareness::AwarenessConfig {
                        attention_intensity: self.spatial_prefs.attention_intensity,
                        body_responsiveness: self.spatial_prefs.body_responsiveness,
                        animation_intensity: self.spatial_prefs.animation_intensity,
                        reduced_motion: self.reduced_motion,
                    };
                    if !self.reduced_motion {
                        self.orbit.step_auto(dt, 0.18 * self.spatial_prefs.camera_sensitivity);
                    }
                    let desired_cam = self.orbit.to_camera(canvas_aspect);
                    self.camera
                        .update_toward(&desired_cam, dt, !self.reduced_motion);
                    let aw_pose = self.awareness.step(
                        dt,
                        elapsed_s,
                        self.camera.eye,
                        selected_head,
                        &open_panel_anchors,
                        &self.last_head_world,
                        &head_activity,
                        &head_warning,
                        &awareness_cfg,
                    );
                    self.last_awareness = Some(aw_pose.clone());

                    let input = crate::leviathan_scene::SceneInput {
                        heads: &heads,
                        selected: selected_head,
                        hovered: self.hovered_head,
                        time: elapsed_s,
                        motion: !self.reduced_motion,
                        quality: if self.adaptive_lod {
                            self.effective_quality
                        } else {
                            self.quality
                        },
                        heart_status: heart,
                        wgpu_atmosphere: self.wgpu_atmosphere,
                        offering_glow,
                        operational_mode: op_mode,
                        focus_head,
                        camera: Some(self.camera.clone()),
                        awareness: self.last_awareness.clone(),
                        allow_camera_drag: !pointer_over_blocker,
                    };
                    let scene_resp = crate::leviathan_scene::show_interactive(ui, &input);
                    if scene_resp.stage_rect.width() > 10.0 {
                        self.last_head_world = scene_resp.head_world_pos;
                        self.last_heart_world = scene_resp.heart_world_pos;
                    }
                    if scene_resp.orbit_delta.length_sq() > 0.01 {
                        let sens = 0.0055 * self.spatial_prefs.camera_sensitivity;
                        self.orbit.auto_orbit = false;
                        self.orbit.orbit_by(
                            -scene_resp.orbit_delta.x * sens,
                            scene_resp.orbit_delta.y * sens * 0.75,
                        );
                    }
                    if scene_resp.pan_delta.length_sq() > 0.01 {
                        let basis = self.camera.basis();
                        self.orbit
                            .pan_by(scene_resp.pan_delta, basis, plan.canvas.height());
                    }
                    if scene_resp.zoom_delta.abs() > 0.01 {
                        self.orbit
                            .zoom_by(scene_resp.zoom_delta * self.spatial_prefs.camera_sensitivity);
                    }
                    if scene_resp.double_clicked {
                        self.open_workspace(Workspace::Overview);
                    }
                    if scene_resp.hovered.is_some() {
                        next_hovered_head = scene_resp.hovered;
                    }
                    if let Some(index) = scene_resp.clicked {
                        if self.workspace == Workspace::Head(index)
                            && (!is_spatial_mode
                                || self.spatial.panels.iter().any(|p| {
                                    p.id == crate::leviathan_spatial::SpatialPanelId::Head(index)
                                        && p.open
                                }))
                        {
                            self.open_workspace(Workspace::Overview);
                        } else {
                            self.open_workspace(Workspace::Head(index));
                        }
                    }

                    self.spatial_blocker_rects.clear();
                    if is_spatial_mode {
                        self.spatial.step(
                            &self.last_head_world,
                            self.last_heart_world,
                            dt,
                            self.reduced_motion,
                        );
                        let stage_p = ui.painter_at(plan.canvas);
                        self.render_spatial_dock(ui.ctx(), plan.canvas, &states);
                        self.render_spatial_panels(ui.ctx(), plan.canvas, elapsed_s, &stage_p);
                    }
                });
                if !is_spatial_mode {
                    let handle = egui::Rect::from_min_max(
                        egui::pos2(plan.details.left(), plan.details.top() - 6.0),
                        egui::pos2(plan.details.right(), plan.details.top() + 3.0),
                    );
                    let response = ui
                        .interact(handle, ui.id().with("analysis-resize"), Sense::drag())
                        .on_hover_cursor(egui::CursorIcon::ResizeVertical);
                    if response.dragged() {
                        let h = (self.details_height - response.drag_delta().y).clamp(100.0, 900.0);
                        self.details_height = h;
                        self.target_details_height = h;
                    }
                    let grip_w = 72.0;
                    let grip_y = plan.details.top() - 1.5;
                    let grip_col = if response.hovered() || response.dragged() {
                        details_accent
                    } else {
                        details_accent.gamma_multiply(0.45)
                    };
                    ui.painter().line_segment(
                        [
                            Pos2::new(plan.details.center().x - grip_w * 0.5, grip_y),
                            Pos2::new(plan.details.center().x + grip_w * 0.5, grip_y),
                        ],
                        Stroke::new(2.0, grip_col),
                    );

                    region(ui, plan.details, "details", Some(details_accent), |ui| {
                        let content_h = plan.bounds.height();
                        ui.horizontal_wrapped(|ui| {
                            section_title(
                                ui,
                                match self.workspace {
                                    Workspace::Overview => "COMMAND OVERVIEW",
                                    Workspace::Treasury => "LEVIATHAN TREASURY",
                                    Workspace::Evolution => "LEVIATHAN EVOLUTION",
                                    Workspace::Head(i) => HEADS[i].0,
                                    Workspace::Positions => "PORTFOLIO / POSITIONS",
                                    Workspace::BlackBox => "EVENT TIMELINE",
                                    Workspace::Source => "SOURCE / CONNECTION",
                                },
                                details_accent,
                            );
                            ui.label(
                                RichText::new("INLINE WORKSPACE / DRAG TOP EDGE")
                                    .monospace()
                                    .size(9.5)
                                    .color(MUTED),
                            );
                            if ui
                                .selectable_label(self.workspace == Workspace::Overview, "Overview")
                                .clicked()
                            {
                                self.open_workspace(Workspace::Overview);
                            }
                            if ui
                                .selectable_label(
                                    self.workspace == Workspace::Treasury,
                                    RichText::new("Treasury").color(Color32::from_rgb(245, 194, 92)),
                                )
                                .clicked()
                            {
                                self.open_workspace(Workspace::Treasury);
                            }
                            if ui
                                .selectable_label(
                                    self.workspace == Workspace::Evolution,
                                    RichText::new("Updates").color(HEADS[6].2),
                                )
                                .clicked()
                            {
                                self.open_workspace(Workspace::Evolution);
                            }
                            if ui
                                .selectable_label(self.workspace == Workspace::Source, "Source")
                                .clicked()
                            {
                                self.open_workspace(Workspace::Source);
                            }
                            if ui
                                .selectable_label(self.workspace == Workspace::BlackBox, "Timeline")
                                .clicked()
                            {
                                self.open_workspace(Workspace::BlackBox);
                            }
                            if ui
                                .selectable_label(self.workspace == Workspace::Positions, "Positions")
                                .clicked()
                            {
                                self.open_workspace(Workspace::Positions);
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .small_button("Expand")
                                    .on_hover_text("Expand lower analytical workspace")
                                    .clicked()
                                {
                                    self.target_details_height = (content_h * 0.40).clamp(240.0, 620.0);
                                }
                                if ui
                                    .small_button("Balanced")
                                    .on_hover_text("Restore balanced workspace height")
                                    .clicked()
                                {
                                    self.target_details_height = (content_h * 0.25).clamp(180.0, 340.0);
                                }
                                if ui
                                    .small_button("Compact")
                                    .on_hover_text("Maximize space for the seven-headed Leviathan")
                                    .clicked()
                                {
                                    self.target_details_height = (content_h * 0.16).clamp(120.0, 220.0);
                                }
                            });
                        });
                        ui.add_space(4.0);
                        egui::ScrollArea::both()
                            .id_salt("integrated-workspace")
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                if self.show_graphics {
                                    self.graphics_controls(ui);
                                }
                                self.body(ui, self.workspace);
                            });
                    });
                }
                region(ui, plan.footer, "footer", None, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new(
                                "SEVEN HEADS. ONE HEART. ONE TREASURY. CONTINUOUS EVOLUTION.",
                            )
                            .monospace()
                            .small()
                            .color(Color32::from_rgb(194, 168, 236)),
                        );
                        ui.label(
                            RichText::new(
                                "Alt+1…7 heads · Alt+T Treasury · Alt+U Updates · F11 fullscreen · idle motion decorative · colored research / silver history",
                            )
                            .small()
                            .color(MUTED),
                        );
                        if self.paused {
                            ui.colored_label(AMBER, "HISTORY VIEW PAUSED");
                        }
                    });
                });
            });
        self.hovered_head = next_hovered_head;
        let build = frame_start.elapsed();
        if let Some(cadence) = cadence {
            self.frame_stats.record(cadence, build);
        }
        let effective_fps = self
            .last_resource_snap
            .as_ref()
            .filter(|s| s.throttle.active)
            .map_or(self.frame_limit, |s| {
                self.frame_limit.min(s.throttle.recommended_frame_cap)
            })
            .clamp(15, 144);
        if let Some(summary) = self.displayed_frame_summary.filter(|sample| {
            cadence.is_some()
                && self.adaptive_lod
                && !self.reduced_motion
                && (frame_number.is_multiple_of(60) || sample.severely_over_budget(effective_fps))
        }) {
            let quality =
                summary.adapt_quality(effective_fps, self.effective_quality, self.quality);
            if quality != self.effective_quality {
                self.effective_quality = quality;
                // Collect fresh timings at the new quality before making another decision.
                self.frame_stats.clear();
                self.displayed_frame_summary = None;
            }
        }
        if self.log_frame_sample && self.frame_stats.len() >= 120 {
            if let Some(summary) = self.frame_stats.summary() {
                self.log_frame_sample = false;
                let renderer = self.renderer.clone();
                let reduced_motion = self.reduced_motion;
                let _ = std::thread::Builder::new()
                    .name("hydra-frame-sample".into())
                    .spawn(move || {
                        crate::startup_diagnostics::log_startup(&format!(
                            "Frame sample: target_hz={effective_fps} reduced_motion={reduced_motion} renderer={renderer} {summary:?}"
                        ));
                    });
            }
        }
        let period = cockpit_repaint_period(self.reduced_motion, minimized, effective_fps);
        let elapsed = frame_start.elapsed();
        let predicted = ui.input(|input| input.predicted_dt);
        ui.ctx()
            .request_repaint_after(cockpit_repaint_delay(period, elapsed, predicted));
    }
}
pub fn run(path: PathBuf) -> eframe::Result {
    run_with_options(path, crate::desktop_renderer::Backend::Auto, false, true)
}
pub fn run_with_options(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
) -> eframe::Result {
    run_configured(
        path,
        backend,
        fullscreen,
        borderless,
        crate::leviathan_scene::SceneQuality::High,
        false,
        60,
    )
}
pub fn run_configured(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
    quality: crate::leviathan_scene::SceneQuality,
    reduced_motion: bool,
    frame_limit: u32,
) -> eframe::Result {
    run_with_initial_tab(
        path,
        backend,
        fullscreen,
        borderless,
        quality,
        reduced_motion,
        frame_limit,
        false,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn run_with_initial_tab(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
    quality: crate::leviathan_scene::SceneQuality,
    reduced_motion: bool,
    frame_limit: u32,
    open_treasury: bool,
) -> eframe::Result {
    run_with_initial_view(
        path,
        backend,
        fullscreen,
        borderless,
        quality,
        reduced_motion,
        frame_limit,
        open_treasury,
        false,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn run_with_initial_view(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
    quality: crate::leviathan_scene::SceneQuality,
    reduced_motion: bool,
    frame_limit: u32,
    open_treasury: bool,
    open_updates: bool,
) -> eframe::Result {
    run_with_initial_state(
        path,
        backend,
        fullscreen,
        borderless,
        quality,
        reduced_motion,
        frame_limit,
        open_treasury,
        open_updates,
        None,
    )
}
#[allow(clippy::too_many_arguments)]
pub fn run_with_initial_state(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
    quality: crate::leviathan_scene::SceneQuality,
    reduced_motion: bool,
    frame_limit: u32,
    open_treasury: bool,
    open_updates: bool,
    initial_head: Option<usize>,
) -> eframe::Result {
    run_with_spatial_state(
        path,
        backend,
        fullscreen,
        borderless,
        quality,
        reduced_motion,
        frame_limit,
        open_treasury,
        open_updates,
        initial_head,
        None,
        None,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn run_with_spatial_state(
    path: PathBuf,
    backend: crate::desktop_renderer::Backend,
    fullscreen: bool,
    borderless: bool,
    quality: crate::leviathan_scene::SceneQuality,
    reduced_motion: bool,
    frame_limit: u32,
    open_treasury: bool,
    open_updates: bool,
    initial_head: Option<usize>,
    mode_override: Option<crate::leviathan_spatial::PresentationMode>,
    orbit_deg: Option<f32>,
) -> eframe::Result {
    let attempts = crate::desktop_renderer::attempts(backend)
        .map_err(|error| eframe::Error::AppCreation(error.into()))?;
    let mut failure: Option<String> = None;
    for backend in attempts {
        let options = crate::desktop_renderer::native_options(backend, fullscreen, borderless)
            .map_err(|error| eframe::Error::AppCreation(error.into()))?;
        let database = path.clone();
        crate::startup_diagnostics::log_startup(&format!(
            "Attempting native renderer backend: {}",
            backend.name()
        ));
        let attempt = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            eframe::run_native(
                "HYDRA — PROJECT LEVIATHAN",
                options,
                Box::new(move |cc| {
                    let mut app = Cockpit::new(cc, database);
                    app.fullscreen = fullscreen;
                    app.borderless = borderless;
                    if let Some(m) = mode_override {
                        app.spatial_prefs.mode = m;
                    }
                    if open_updates {
                        app.open_workspace(Workspace::Evolution);
                        app.details_height = 520.0;
                        app.target_details_height = 520.0;
                    } else if open_treasury {
                        app.open_workspace(Workspace::Treasury);
                        app.details_height = 520.0;
                        app.target_details_height = 520.0;
                    } else if let Some(h) = initial_head.filter(|&i| i < 7) {
                        app.open_workspace(Workspace::Head(h));
                        app.details_height = 360.0;
                        app.target_details_height = 360.0;
                    }
                    if let Some(deg) = orbit_deg {
                        app.orbit.auto_orbit = false;
                        app.orbit.set_orbit_deg(deg, None, None);
                    }
                    app.configure_presentation(quality, reduced_motion, frame_limit);
                    app.camera = app.orbit.to_camera(1.65);
                    Ok(Box::new(app))
                }),
            )
        }));
        match attempt {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(error)) => {
                let msg = format!("Native {} startup failed: {error}", backend.name());
                eprintln!("{msg}");
                crate::startup_diagnostics::log_startup(&msg);
                failure = Some(msg);
            }
            Err(panic_payload) => {
                let reason = if let Some(s) = panic_payload.downcast_ref::<&str>() {
                    (*s).to_owned()
                } else if let Some(s) = panic_payload.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "renderer panic".into()
                };
                let msg = format!(
                    "Native {} backend panicked during initialization: {reason}",
                    backend.name()
                );
                eprintln!("{msg}");
                crate::startup_diagnostics::log_startup(&msg);
                failure = Some(msg);
            }
        }
    }
    Err(eframe::Error::AppCreation(
        failure
            .unwrap_or_else(|| "No native renderer attempt was available".into())
            .into(),
    ))
}
fn region(
    ui: &mut egui::Ui,
    rect: egui::Rect,
    id: &str,
    accent: Option<Color32>,
    contents: impl FnOnce(&mut egui::Ui),
) {
    if rect.width() < 1.0 || rect.height() < 1.0 {
        return;
    }
    let framed = accent.is_some();
    if let Some(accent_col) = accent {
        let painter = ui.painter();
        painter.rect_filled(rect, 7.0, PANEL);
        painter.rect_stroke(
            rect,
            7.0,
            Stroke::new(1.0, Color32::from_rgb(44, 36, 70)),
            egui::StrokeKind::Inside,
        );
        // Subtle luminous top accent hairline + corner brackets.
        let top_line_col =
            Color32::from_rgba_unmultiplied(accent_col.r(), accent_col.g(), accent_col.b(), 95);
        painter.line_segment(
            [
                Pos2::new(rect.left() + 14.0, rect.top() + 0.5),
                Pos2::new(rect.right() - 14.0, rect.top() + 0.5),
            ],
            Stroke::new(1.2, top_line_col),
        );
        let corner_col =
            Color32::from_rgba_unmultiplied(accent_col.r(), accent_col.g(), accent_col.b(), 165);
        let arm = 9.0;
        for (cx, cy, dx, dy) in [
            (rect.left() + 1.0, rect.top() + 1.0, 1.0, 1.0),
            (rect.right() - 1.0, rect.top() + 1.0, -1.0, 1.0),
            (rect.left() + 1.0, rect.bottom() - 1.0, 1.0, -1.0),
            (rect.right() - 1.0, rect.bottom() - 1.0, -1.0, -1.0),
        ] {
            painter.line_segment(
                [Pos2::new(cx, cy), Pos2::new(cx + dx * arm, cy)],
                Stroke::new(1.2, corner_col),
            );
            painter.line_segment(
                [Pos2::new(cx, cy), Pos2::new(cx, cy + dy * arm)],
                Stroke::new(1.2, corner_col),
            );
        }
    }
    let inner = rect.shrink(if framed { 12.0 } else { 2.0 });
    ui.scope_builder(
        egui::UiBuilder::new()
            .id_salt(id)
            .max_rect(inner)
            .layout(egui::Layout::top_down(egui::Align::Min)),
        |ui| {
            ui.set_clip_rect(rect);
            contents(ui);
        },
    );
}
fn section_title(ui: &mut egui::Ui, text: &str, color: Color32) {
    ui.label(
        RichText::new(text)
            .monospace()
            .size(11.5)
            .strong()
            .color(color),
    );
}
fn pill(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgb(13, 15, 27))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.42)))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(7, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot, _) = ui.allocate_exact_size(Vec2::new(5.0, 5.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 2.3, color);
                ui.label(RichText::new(text).monospace().size(9.5).color(color));
            });
        });
}
fn mini_stat(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    egui::Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(0.8, Color32::from_rgb(38, 36, 62)))
        .corner_radius(5)
        .inner_margin(egui::Margin::symmetric(8, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(label).monospace().size(8.5).color(MUTED));
            ui.label(
                RichText::new(value)
                    .monospace()
                    .size(13.5)
                    .strong()
                    .color(color),
            );
        });
}

fn nav(ui: &mut egui::Ui, current: &mut Workspace, target: Workspace, label: &str, color: Color32) {
    let selected = *current == target;
    let resp = egui::Frame::new()
        .fill(if selected {
            Color32::from_rgb(36, 24, 62)
        } else {
            Color32::from_rgb(12, 14, 25)
        })
        .stroke(Stroke::new(
            0.9,
            if selected {
                AMETHYST.gamma_multiply(0.75)
            } else {
                Color32::from_rgb(36, 34, 58)
            },
        ))
        .corner_radius(4)
        .inner_margin(egui::Margin::symmetric(9, 5))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(label)
                    .monospace()
                    .size(10.5)
                    .strong()
                    .color(if selected {
                        Color32::from_rgb(236, 224, 255)
                    } else {
                        color
                    }),
            );
        });
    let click = ui.interact(
        resp.response.rect,
        ui.id().with(("nav-btn", label)),
        Sense::click(),
    );
    if click.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if click.clicked() {
        *current = target;
    }
    ui.add_space(4.0);
}
fn card(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::default()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, Color32::from_rgb(42, 42, 72)))
        .corner_radius(7)
        .inner_margin(12)
        .show(ui, contents);
}
fn metric(ui: &mut egui::Ui, label: &str, value: &str, color: Color32) {
    let resp = egui::Frame::default()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.32)))
        .corner_radius(7)
        .inner_margin(egui::Margin {
            left: 14,
            right: 12,
            top: 10,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_min_width(148.0);
            ui.label(RichText::new(label).small().color(MUTED));
            ui.label(
                RichText::new(value)
                    .size(22.0)
                    .monospace()
                    .strong()
                    .color(color),
            );
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_max(
            r.left_top() + Vec2::new(2.0, 6.0),
            Pos2::new(r.left() + 4.5, r.bottom() - 6.0),
        ),
        1.5,
        color,
    );
}
fn count_text(data: &TelemetrySnapshot, table: &str) -> String {
    data.count(table)
        .map(|c| format!("{}{}", c.value, if c.capped { "+" } else { "" }))
        .unwrap_or_else(|| "unavailable".into())
}
fn matches(filter: &str, values: &[&str]) -> bool {
    filter.is_empty()
        || values
            .iter()
            .any(|v| v.to_lowercase().contains(&filter.to_lowercase()))
}
fn fingerprints(data: &TelemetrySnapshot) -> [String; 7] {
    [
        data.signals
            .iter()
            .map(|s| s.symbol.as_str())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>()
            .join(","),
        data.signals
            .first()
            .map(|s| format!("{}{}{}", s.at, s.symbol, s.strategy))
            .unwrap_or_default(),
        count_text(data, "trade_context"),
        serde_json::to_string(&data.risk_accounts).unwrap_or_default(),
        data.intents
            .iter()
            .map(|i| format!("{}:{}", i.id, i.state))
            .collect::<Vec<_>>()
            .join("|"),
        String::new(),
        String::new(),
    ]
}
fn positions(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    ui.label(RichText::new("Persisted local positions · account attribution is inherited from the engine database · marks and current unrealized PnL unavailable").color(MUTED));
    if data.positions.is_empty() {
        ui.label("No open position rows in this snapshot.");
        return;
    }
    egui::Grid::new("positions").striped(true).show(ui, |ui| {
        for title in ["Instrument", "Side", "Quantity", "Entry", "Stop", "Owner"] {
            ui.strong(title);
        }
        ui.end_row();
        for p in &data.positions {
            ui.monospace(&p.symbol);
            ui.colored_label(if p.side == "LONG" { EMERALD } else { AMBER }, &p.side);
            ui.monospace(format!("{:.8}", p.size));
            ui.monospace(format!("{:.5}", p.entry_price));
            ui.monospace(
                p.stop_price
                    .map(|v| format!("{v:.5}"))
                    .unwrap_or_else(|| "unavailable".into()),
            );
            ui.label(p.strategy.as_deref().unwrap_or("unattributed"));
            ui.end_row();
        }
    });
}
fn journal(ui: &mut egui::Ui, data: &TelemetrySnapshot, filter: &str) {
    ui.heading("Durable execution journal");
    ui.label(
        RichText::new("Resting, submitted and unknown outcomes are not confirmed fills.")
            .color(MUTED),
    );
    egui::Grid::new("journal").striped(true).show(ui, |ui| {
        for title in ["Updated", "Instrument", "State", "Client intent ID"] {
            ui.strong(title);
        }
        ui.end_row();
        for row in &data.intents {
            if !matches(filter, &[&row.symbol, &row.state, &row.id]) {
                continue;
            }
            ui.monospace(&row.updated_at);
            ui.monospace(&row.symbol);
            ui.colored_label(
                if matches!(row.state.as_str(), "applied" | "rejected") {
                    MUTED
                } else {
                    AMBER
                },
                &row.state,
            );
            ui.monospace(&row.id);
            ui.end_row();
        }
    });
}
fn fills(ui: &mut egui::Ui, data: &TelemetrySnapshot, filter: &str) {
    ui.heading("Exchange fill evidence");
    if !data.has_table("ledger_fills") {
        ui.label("Authoritative fill ledger schema unavailable.");
        return;
    }
    ui.label(RichText::new("Fees retain their actual currency. A fill subtotal is not a reconciled round-trip net PnL.").color(MUTED));
    egui::Grid::new("fills").striped(true).show(ui, |ui| {
        for title in [
            "Scope",
            "Instrument",
            "Order / fill",
            "Quantity",
            "Price",
            "Fee",
        ] {
            ui.strong(title);
        }
        ui.end_row();
        for f in &data.fills {
            if !matches(filter, &[&f.scope, &f.symbol, &f.order_id, &f.fill_id]) {
                continue;
            }
            ui.monospace(&f.scope);
            ui.monospace(&f.symbol);
            ui.monospace(format!("{} / {}", f.order_id, f.fill_id));
            ui.monospace(&f.quantity);
            ui.monospace(&f.price);
            ui.monospace(match (&f.fee_amount, &f.fee_currency) {
                (Some(a), Some(c)) => format!("{a} {c}"),
                _ => "unknown".into(),
            });
            ui.end_row();
        }
    });
}
fn signals(ui: &mut egui::Ui, data: &TelemetrySnapshot, filter: &str) {
    if data.signals.is_empty() {
        ui.label("No recorded signals in this snapshot.");
        return;
    }
    egui::Grid::new("signals").striped(true).show(ui, |ui| {
        for title in [
            "Time",
            "Instrument",
            "Strategy",
            "Side",
            "Confidence",
            "Recorded explanation",
        ] {
            ui.strong(title);
        }
        ui.end_row();
        for s in &data.signals {
            if !matches(filter, &[&s.symbol, &s.strategy, &s.reason]) {
                continue;
            }
            ui.monospace(&s.at);
            ui.monospace(&s.symbol);
            ui.label(&s.strategy);
            ui.label(&s.side);
            ui.monospace(format!("{:.1}%", s.confidence * 100.0));
            ui.label(&s.reason);
            ui.end_row();
        }
    });
}
fn events(ui: &mut egui::Ui, data: &TelemetrySnapshot, filter: &str) {
    egui::Grid::new("events").striped(true).show(ui, |ui| {
        for title in ["Time", "Source", "Classification", "Redacted diagnostic"] {
            ui.strong(title);
        }
        ui.end_row();
        for e in &data.events {
            if !matches(filter, &[&e.subsystem, &e.classification, &e.detail]) {
                continue;
            }
            ui.monospace(&e.at);
            ui.colored_label(
                if e.subsystem == "AEGIS" {
                    EMERALD
                } else {
                    CYAN
                },
                &e.subsystem,
            );
            ui.label(&e.classification);
            ui.label(&e.detail);
            ui.end_row();
        }
    });
}
fn observed_markets(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    ui.label(RichText::new("Instruments observed in the recent persisted signal window. Liquidity/funding ranking and dynamic discovery are not implemented here.").color(MUTED));
    let mut markets = std::collections::BTreeMap::<&str, (usize, &str)>::new();
    for s in &data.signals {
        let value = markets.entry(&s.symbol).or_insert((0, &s.at));
        value.0 += 1;
    }
    egui::Grid::new("observed").striped(true).show(ui, |ui| {
        for t in ["Instrument", "Recent signal rows", "Latest recorded signal"] {
            ui.strong(t);
        }
        ui.end_row();
        for (market, (count, latest)) in markets {
            ui.monospace(market);
            ui.monospace(count.to_string());
            ui.monospace(latest);
            ui.end_row();
        }
    });
}
fn risk(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    ui.label(RichText::new("Persistent policy and reservation evidence, separated by account. No risk action is available from this viewer.").color(MUTED));
    if !data.has_table("aegis_accounts") {
        ui.label("Aegis persistent schema unavailable.");
        return;
    }
    for account in &data.risk_accounts {
        card(ui, |ui| {
            ui.monospace(&account.account);
            ui.colored_label(
                if account.breaker_reason.is_some() {
                    AMBER
                } else {
                    EMERALD
                },
                account
                    .breaker_reason
                    .as_deref()
                    .unwrap_or("No persisted breaker latched · current readiness unverified"),
            );
            ui.label(format!(
                "Recorded equity peak: {} · snapshot revision: {}",
                account.high_water_equity,
                account
                    .snapshot_revision
                    .map(|r| r.to_string())
                    .unwrap_or_else(|| "unavailable".into())
            ));
            ui.label(format!(
                "Active reservations: {}{} · reserved notional: {}",
                account.active_reservations.value,
                if account.active_reservations.capped {
                    "+"
                } else {
                    ""
                },
                account
                    .reserved_notional
                    .as_deref()
                    .unwrap_or("unavailable")
            ));
        });
        ui.add_space(8.0);
    }
}
fn schema(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    egui::Grid::new("schema").striped(true).show(ui, |ui| {
        ui.strong("Source table");
        ui.strong("Availability");
        ui.strong("Bounded record count");
        ui.end_row();
        for table in &data.tables {
            ui.monospace(&table.name);
            ui.colored_label(
                if table.available { EMERALD } else { MUTED },
                if table.available {
                    "present"
                } else {
                    "unavailable"
                },
            );
            ui.monospace(count_text(data, &table.name));
            ui.end_row();
        }
    });
}
fn equity_chart(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    ui.heading("Recorded Hyperliquid equity");
    ui.label(RichText::new("Historical database snapshots · account attribution unavailable · not a current account balance").small().color(MUTED));
    let points: Vec<_> = data
        .equity
        .iter()
        .filter(|p| p.venue == "hyperliquid")
        .collect();
    if points.len() < 2 {
        ui.label("At least two recorded snapshots are needed for a historical curve.");
        return;
    }
    let min = points
        .iter()
        .map(|p| p.recorded_equity)
        .fold(f64::INFINITY, f64::min);
    let max = points
        .iter()
        .map(|p| p.recorded_equity)
        .fold(f64::NEG_INFINITY, f64::max);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width().max(300.0), 130.0),
        Sense::hover(),
    );
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 7, SURFACE);
    painter.rect_stroke(
        rect,
        7,
        Stroke::new(1.0, Color32::from_rgb(38, 44, 68)),
        egui::StrokeKind::Inside,
    );
    let plot = rect.shrink2(Vec2::new(14.0, 14.0));
    // Subtle reference gridlines.
    for row in 0..=3 {
        let y = plot.top() + plot.height() * row as f32 / 3.0;
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(0.6, Color32::from_rgba_unmultiplied(128, 136, 174, 34)),
        );
    }
    let span = (max - min).max(1e-9);
    let line: Vec<_> = points
        .iter()
        .enumerate()
        .map(|(i, p)| {
            Pos2::new(
                plot.left() + plot.width() * i as f32 / (points.len() - 1) as f32,
                plot.bottom() - plot.height() * ((p.recorded_equity - min) / span) as f32,
            )
        })
        .collect();
    // Subtle translucent emerald ribbon under the recorded equity curve.
    for pair in line.windows(2) {
        painter.add(egui::Shape::convex_polygon(
            vec![
                pair[0],
                pair[1],
                Pos2::new(pair[1].x, plot.bottom()),
                Pos2::new(pair[0].x, plot.bottom()),
            ],
            Color32::from_rgba_unmultiplied(58, 232, 165, 22),
            Stroke::NONE,
        ));
    }
    painter.add(egui::Shape::line(
        line.clone(),
        Stroke::new(4.5, Color32::from_rgba_unmultiplied(58, 232, 165, 36)),
    ));
    painter.add(egui::Shape::line(line.clone(), Stroke::new(1.8, EMERALD)));
    if let Some(last) = line.last() {
        painter.circle_filled(*last, 3.0, EMERALD);
    }
    if let Some(ptr) = response.hover_pos().filter(|p| plot.contains(*p)) {
        let u = ((ptr.x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0);
        let idx = ((u * (line.len() - 1) as f32).round() as usize).min(line.len() - 1);
        let pt_pos = line[idx];
        let pt_data = points[idx];
        painter.line_segment(
            [
                Pos2::new(pt_pos.x, plot.top()),
                Pos2::new(pt_pos.x, plot.bottom()),
            ],
            Stroke::new(0.8, Color32::from_rgba_unmultiplied(186, 152, 248, 120)),
        );
        painter.circle_stroke(pt_pos, 5.0, Stroke::new(1.5, Color32::WHITE));
        response.on_hover_text(format!(
            "Snapshot {} · Equity {:.2} · {}\nVisible min {:.2}, max {:.2} ({} snapshots).",
            idx + 1,
            pt_data.recorded_equity,
            pt_data.at,
            min,
            max,
            points.len()
        ));
    } else {
        response.on_hover_text(format!("{} snapshots, ordered by persistence. Visible min {:.2}, max {:.2}. Hover chart for exact snapshot readout.",points.len(),min,max));
    }
    ui.horizontal_wrapped(|ui| {
        ui.monospace(format!("min {min:.2} / max {max:.2}"));
        ui.label(
            RichText::new(format!(
                "{} → {}",
                points.first().unwrap().at,
                points.last().unwrap().at
            ))
            .small()
            .color(MUTED),
        );
    });
}

fn nexus_lifecycle_pipeline(ui: &mut egui::Ui, data: &TelemetrySnapshot) {
    use crate::leviathan_state::LifecycleEvidence;
    let mut prepared = 0usize;
    let mut submitted = 0usize;
    let mut acked = 0usize;
    let mut fill_rec = 0usize;
    let mut unresolved = 0usize;
    for intent in &data.intents {
        match LifecycleEvidence::from_recorded_status(&intent.state) {
            LifecycleEvidence::Prepared => prepared += 1,
            LifecycleEvidence::Submitted => submitted += 1,
            LifecycleEvidence::Acknowledged => acked += 1,
            LifecycleEvidence::FillRecorded => fill_rec += 1,
            LifecycleEvidence::Unresolved | LifecycleEvidence::Other => unresolved += 1,
        }
    }
    ui.label(
        RichText::new("NEXUS EXECUTION LIFECYCLE STAGE COUNTS (LOCAL EVIDENCE ONLY)")
            .monospace()
            .small()
            .color(HEADS[4].2),
    );
    ui.horizontal_wrapped(|ui| {
        metric(ui, "PREPARED", &prepared.to_string(), MUTED);
        metric(ui, "SUBMITTED", &submitted.to_string(), CYAN);
        metric(ui, "ACKNOWLEDGED", &acked.to_string(), HEADS[4].2);
        metric(ui, "FILL RECORDED", &fill_rec.to_string(), EMERALD);
        metric(
            ui,
            "UNRESOLVED / OTHER",
            &unresolved.to_string(),
            if unresolved > 0 { AMBER } else { MUTED },
        );
    });
}
