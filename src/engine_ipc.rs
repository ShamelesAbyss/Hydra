//! Authenticated Local Control IPC for the Live Trading Engine (`v1.16.0 | PROJECT CONVERGENCE`).
//!
//! Security & privilege-boundary invariants:
//! - Binds strictly to localhost (`127.0.0.1`) with an OS-scoped control descriptor containing a
//!   256-bit secret token, PID, and endpoint port (`chmod 0600` on Unix; best-effort user ACL on
//!   Windows).
//! - Accepted sockets explicitly restore blocking mode (`set_nonblocking(false)`) before applying
//!   timeouts and bounded chunk reading (`MAX_ENGINE_IPC_BYTES`), preventing Windows 10054 RSTs on
//!   fragmented/concurrent traffic and allowing clean Write-half shutdown after flushing responses.
//! - Constant-time token verification + strictly increasing `nonce` replay protection + timestamp
//!   freshness check.
//! - Unauthorized, malformed, oversized, or timed-out requests NEVER report healthy/dormant status:
//!   they fail closed with `mode: "UNKNOWN"`, `protective_stops_verified: false`, and
//!   `maintenance_ready: false`.
//! - Binds to the real `EngineControlAuthority` (mode, emergency suspension, stop flag, breaker
//!   state, and optional durable SQLite `meta_kv` state + JSONL audit log).

use anyhow::{ensure, Context, Result};
use chrono::Utc;
use rusqlite::params;
use serde::{Deserialize, Serialize};
use sha3::{Digest, Sha3_256};
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const MAX_ENGINE_IPC_BYTES: u64 = 16 * 1024;
pub const MAX_IPC_CLOCK_SKEW_MS: i64 = 30_000;
pub const MAX_CONCURRENT_IPC_CLIENTS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineControlDescriptor {
    pub schema_version: u32,
    pub engine_id: String,
    pub pid: u32,
    pub port: u16,
    pub token_hex: String,
    pub started_at_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionExplanation {
    pub timestamp_ms: i64,
    pub symbol: String,
    pub strategy: String,
    pub outcome: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
#[allow(clippy::large_enum_variant)]
pub enum EngineControlCommand {
    Heartbeat,
    SupervisorHeartbeat {
        supervisor_pid: u32,
    },
    GetState,
    RequestModeTransition {
        target_mode: String,
        reason: String,
    },
    ValidatePolicy,
    ActivateRestrictedPilot {
        limits: crate::live_gate::MonitoredPilotLimits,
        owner_consent_statement: String,
        expected_strategy_config_sha3: String,
        expected_risk_policy_sha3: String,
    },
    ActivateAutonomousTestnet {
        limits: crate::live_gate::MonitoredPilotLimits,
        owner_consent_statement: String,
        expected_strategy_config_sha3: String,
        expected_risk_policy_sha3: String,
    },
    PauseNewEntries {
        reason: String,
    },
    ResumeEntries {
        reason: String,
    },
    RevokePilot {
        reason: String,
    },
    EmergencySuspend {
        reason: String,
    },
    ControlledCloseAndShutdown {
        confirmation: String,
    },
    AuditedBreakerRearm {
        operator_id: String,
        reason: String,
        reset_equity_peak: bool,
    },
    GetPositionProtection,
    MaintenanceReadiness,
    RenewPilotSupervision {
        session_id: String,
    },
    GracefulShutdown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthenticatedEngineRequest {
    pub token_hex: String,
    pub nonce: u64,
    pub issued_at_ms: i64,
    pub command: EngineControlCommand,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineControlResponse {
    pub ok: bool,
    pub engine_id: String,
    pub pid: u32,
    pub mode: String,
    pub emergency_suspended: bool,
    pub breaker_latched: bool,
    pub open_positions: usize,
    pub unresolved_intents: usize,
    pub protective_stops_verified: bool,
    pub maintenance_ready: bool,
    pub message: String,
    pub timestamp_ms: i64,
    /// Genuine engine loop progress (monotonic tick counter), not IPC response freshness.
    #[serde(default)]
    pub engine_ticks: u64,
    /// Engine-side wall clock of the last completed loop tick.
    #[serde(default)]
    pub last_tick_ms: i64,
    /// Whether an active restricted pilot grant is attached (never implies eligibility).
    #[serde(default)]
    pub pilot_active: bool,
    /// Human-readable reason new entries are currently blocked (empty when not blocked).
    #[serde(default)]
    pub entry_block_reason: String,
    #[serde(default)]
    pub supervisor_pid: Option<u32>,
    #[serde(default)]
    pub last_supervisor_heartbeat_ms: i64,
    #[serde(default)]
    pub supervisor_alive: bool,
    #[serde(default)]
    pub active_pilot_session_id: Option<String>,
    #[serde(default)]
    pub account_masked: String,
    #[serde(default)]
    pub pilot_session_remaining_secs: Option<i64>,
    #[serde(default)]
    pub pilot_lease_remaining_secs: Option<i64>,
    #[serde(default)]
    pub pilot_limits_summary: String,
    #[serde(default)]
    pub equity_usd: Option<String>,
    #[serde(default)]
    pub drawdown_pct: Option<String>,
    #[serde(default)]
    pub daily_pnl_usd: String,
    #[serde(default)]
    pub session_pnl_usd: String,
    #[serde(default)]
    pub settled_fills_count: usize,
    #[serde(default)]
    pub settled_fees_usd: String,
    #[serde(default)]
    pub settled_funding_usd: String,
    #[serde(default)]
    pub recovery_status: String,
    #[serde(default)]
    pub controlled_close_requested: bool,
    #[serde(default)]
    pub deployed_strategy_config_sha3: String,
    #[serde(default)]
    pub deployed_risk_policy_sha3: String,
    #[serde(default)]
    pub network: String,
    #[serde(default)]
    pub entries_paused: bool,
    #[serde(default)]
    pub active_strategy_id: String,
    #[serde(default)]
    pub active_regime: String,
    #[serde(default)]
    pub recent_decisions: Vec<DecisionExplanation>,
    #[serde(default)]
    pub tick_latency_ms: u64,
}

#[derive(Debug, Clone)]
pub struct EngineAuthoritativeState {
    pub engine_id: String,
    pub mode: String,
    pub emergency_suspended: bool,
    pub breaker_latched: bool,
    pub open_positions: usize,
    pub unresolved_intents: usize,
    pub protective_stops_verified: bool,
    pub shutdown_requested: bool,
    pub controlled_close_requested: bool,
    pub active_pilot_session_id: Option<String>,
    /// Timestamp of the latest renewal accepted by the grant authority.
    pub last_supervision_renewed_ms: i64,
    pub engine_ticks: u64,
    pub last_tick_ms: i64,
    pub entry_block_reason: String,
    pub supervisor_pid: Option<u32>,
    pub last_supervisor_heartbeat_ms: i64,
    pub supervisor_alive: bool,
    pub account_masked: String,
    pub pilot_session_remaining_secs: Option<i64>,
    pub pilot_lease_remaining_secs: Option<i64>,
    pub pilot_limits_summary: String,
    pub equity_usd: Option<String>,
    pub drawdown_pct: Option<String>,
    pub daily_pnl_usd: String,
    pub session_pnl_usd: String,
    pub settled_fills_count: usize,
    pub settled_fees_usd: String,
    pub settled_funding_usd: String,
    pub recovery_status: String,
    pub deployed_strategy_config_sha3: String,
    pub deployed_risk_policy_sha3: String,
    pub network: String,
    pub entries_paused: bool,
    pub active_strategy_id: String,
    pub active_regime: String,
    pub recent_decisions: Vec<DecisionExplanation>,
    pub tick_latency_ms: u64,
}

impl EngineAuthoritativeState {
    pub fn dormant(engine_id: impl Into<String>) -> Self {
        Self {
            engine_id: engine_id.into(),
            mode: "DORMANT".into(),
            emergency_suspended: false,
            breaker_latched: false,
            open_positions: 0,
            unresolved_intents: 0,
            protective_stops_verified: true,
            shutdown_requested: false,
            controlled_close_requested: false,
            active_pilot_session_id: None,
            last_supervision_renewed_ms: 0,
            engine_ticks: 0,
            last_tick_ms: 0,
            entry_block_reason: String::new(),
            supervisor_pid: None,
            last_supervisor_heartbeat_ms: 0,
            supervisor_alive: false,
            account_masked: String::new(),
            pilot_session_remaining_secs: None,
            pilot_lease_remaining_secs: None,
            pilot_limits_summary: String::new(),
            equity_usd: None,
            drawdown_pct: None,
            daily_pnl_usd: "0".into(),
            session_pnl_usd: "0".into(),
            settled_fills_count: 0,
            settled_fees_usd: "0".into(),
            settled_funding_usd: "0".into(),
            recovery_status: "idle".into(),
            deployed_strategy_config_sha3: String::new(),
            deployed_risk_policy_sha3: String::new(),
            network: "mainnet".into(),
            entries_paused: false,
            active_strategy_id: String::new(),
            active_regime: String::new(),
            recent_decisions: Vec::new(),
            tick_latency_ms: 0,
        }
    }

    pub fn is_maintenance_ready(&self) -> bool {
        !matches!(
            self.mode.as_str(),
            "AWAKENED" | "GUARDIAN" | "RESTRICTED_PILOT" | "AUTONOMOUS_TESTNET" | "CLOSING"
        ) && self.open_positions == 0
            && self.unresolved_intents == 0
    }
}

pub type PilotActivationHandler = Arc<
    dyn Fn(
            &crate::live_gate::MonitoredPilotLimits,
            &str,
            &str,
            &str,
            i64,
        ) -> Result<crate::live_gate::MonitoredPilotGrant>
        + Send
        + Sync,
>;

pub const CONTROLLED_CLOSE_CONFIRMATION: &str = "CONFIRM CONTROLLED CLOSE AND SHUTDOWN";

/// Shared authoritative handle connecting the running `Engine` loop, persistent SQLite
/// `Storage` metadata, and the authenticated `EngineIpcServer`.
#[derive(Clone)]
pub struct EngineControlAuthority {
    pub state: Arc<Mutex<EngineAuthoritativeState>>,
    pub stop_flag: Arc<AtomicBool>,
    pub storage: Option<crate::storage::Storage>,
    /// Shared restricted-pilot authority (renewal/revocation applied directly to the live grant).
    pub pilot: crate::live_gate::PilotAuthorityCell,
    pilot_activator: Arc<Mutex<Option<PilotActivationHandler>>>,
    testnet_activator: Arc<Mutex<Option<PilotActivationHandler>>>,
}

impl EngineControlAuthority {
    pub fn new(
        engine_id: impl Into<String>,
        stop_flag: Arc<AtomicBool>,
        storage: Option<crate::storage::Storage>,
    ) -> Self {
        let mut st = EngineAuthoritativeState::dormant(engine_id);
        if let Some(ref store) = storage {
            let saved = store.with_conn(|conn| {
                let mode: Option<String> = conn
                    .query_row(
                        "SELECT value FROM meta_kv WHERE key='engine_mode'",
                        [],
                        |r| r.get(0),
                    )
                    .ok();
                let susp: Option<String> = conn
                    .query_row(
                        "SELECT value FROM meta_kv WHERE key='engine_emergency_suspended'",
                        [],
                        |r| r.get(0),
                    )
                    .ok();
                (mode, susp)
            });
            if saved.1.as_deref() == Some("true") {
                st.emergency_suspended = true;
                st.mode = "SUSPENDED".into();
            } else if let Some(m) = saved.0 {
                // Fail-closed: never auto-resume live execution on startup.
                if matches!(
                    m.as_str(),
                    "SUSPENDED" | "OBSERVATION" | "SIMULATION" | "DORMANT"
                ) {
                    st.mode = m;
                }
            }
        }
        let pilot = crate::live_gate::PilotAuthorityCell::new();
        if st.emergency_suspended {
            pilot.set_emergency_suspended(true);
        }
        Self {
            state: Arc::new(Mutex::new(st)),
            stop_flag,
            storage,
            pilot,
            pilot_activator: Arc::new(Mutex::new(None)),
            testnet_activator: Arc::new(Mutex::new(None)),
        }
    }

    pub fn set_pilot_activator(&self, handler: PilotActivationHandler) {
        *self.pilot_activator.lock().unwrap() = Some(handler);
    }

    pub fn set_testnet_activator(&self, handler: PilotActivationHandler) {
        *self.testnet_activator.lock().unwrap() = Some(handler);
    }

    pub fn set_network(&self, network: impl Into<String>) {
        self.state.lock().unwrap().network = network.into();
    }

    pub fn set_active_strategy_and_regime(
        &self,
        strategy_id: impl Into<String>,
        regime: impl Into<String>,
    ) {
        let mut st = self.state.lock().unwrap();
        st.active_strategy_id = strategy_id.into();
        st.active_regime = regime.into();
    }

    pub fn set_tick_latency_ms(&self, latency_ms: u64) {
        self.state.lock().unwrap().tick_latency_ms = latency_ms;
    }

    pub fn record_decision(&self, item: DecisionExplanation) {
        let mut st = self.state.lock().unwrap();
        // Avoid spamming identical consecutive explanations every 1s tick on idle holds.
        if let Some(last) = st.recent_decisions.last() {
            if last.symbol == item.symbol
                && last.strategy == item.strategy
                && last.outcome == item.outcome
                && last.reason == item.reason
            {
                return;
            }
        }
        st.recent_decisions.push(item);
        if st.recent_decisions.len() > 24 {
            let drain = st.recent_decisions.len() - 24;
            st.recent_decisions.drain(..drain);
        }
    }

    pub fn is_entries_paused(&self) -> bool {
        self.state.lock().unwrap().entries_paused || self.pilot.is_entries_paused()
    }

    pub fn configure_supervisor(&self, supervisor_pid: Option<u32>, started_ms: i64) {
        let mut st = self.state.lock().unwrap();
        st.supervisor_pid = supervisor_pid;
        if let Some(pid) = supervisor_pid {
            st.last_supervisor_heartbeat_ms = started_ms;
            st.supervisor_alive = pid > 0 && crate::watchdog::is_process_alive(pid);
            self.pilot
                .set_supervisor_status(true, st.supervisor_alive, None);
        } else {
            st.supervisor_alive = false;
            self.pilot.set_supervisor_status(false, false, None);
        }
    }

    pub fn set_account_masked(&self, masked: impl Into<String>) {
        self.state.lock().unwrap().account_masked = masked.into();
    }

    pub fn set_deployed_digests(
        &self,
        strat_sha3: impl Into<String>,
        risk_sha3: impl Into<String>,
    ) {
        let s = strat_sha3.into();
        let r = risk_sha3.into();
        {
            let mut st = self.state.lock().unwrap();
            st.deployed_strategy_config_sha3 = s.clone();
            st.deployed_risk_policy_sha3 = r.clone();
        }
        self.pilot.set_deployed_digests(s, r);
    }

    /// Records genuine engine loop progress for watchdog heartbeat probes.
    pub fn record_tick(&self, tick: u64, now_ms: i64, entry_block_reason: &str) {
        let mut st = self.state.lock().unwrap();
        st.engine_ticks = st.engine_ticks.max(tick);
        st.last_tick_ms = st.last_tick_ms.max(now_ms);
        st.entry_block_reason = entry_block_reason.to_string();
        st.active_pilot_session_id = self.pilot.active_session_id();
    }

    pub fn snapshot(&self) -> EngineAuthoritativeState {
        self.state.lock().unwrap().clone()
    }

    pub fn is_emergency_suspended(&self) -> bool {
        self.state.lock().unwrap().emergency_suspended
    }

    pub fn set_active_pilot_session_id(&self, session_id: Option<String>) {
        self.state.lock().unwrap().active_pilot_session_id = session_id;
    }

    pub fn update_runtime_status(
        &self,
        open_positions: usize,
        unresolved_intents: usize,
        protective_stops_verified: bool,
        breaker_latched: bool,
    ) {
        let mut st = self.state.lock().unwrap();
        st.open_positions = open_positions;
        st.unresolved_intents = unresolved_intents;
        st.protective_stops_verified = protective_stops_verified;
        st.breaker_latched = breaker_latched;
        if st.shutdown_requested {
            self.stop_flag.store(true, Ordering::SeqCst);
        }
    }

    pub fn persist_state(&self) {
        let Some(ref store) = self.storage else {
            return;
        };
        let st = self.state.lock().unwrap().clone();
        // Fail-closed on restart: never persist RESTRICTED_PILOT or CLOSING as a restartable mode.
        let persisted_mode = if st.emergency_suspended {
            "SUSPENDED"
        } else if matches!(
            st.mode.as_str(),
            "SUSPENDED" | "OBSERVATION" | "SIMULATION" | "DORMANT"
        ) {
            st.mode.as_str()
        } else {
            "OBSERVATION"
        };
        let now = Utc::now().to_rfc3339();
        let _ = store.with_conn(|conn| -> Result<()> {
            conn.execute(
                "INSERT INTO meta_kv(key,value,updated_at) VALUES('engine_mode',?1,?2)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                params![persisted_mode, now],
            )?;
            conn.execute(
                "INSERT INTO meta_kv(key,value,updated_at) VALUES('engine_emergency_suspended',?1,?2)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                params![if st.emergency_suspended { "true" } else { "false" }, now],
            )?;
            conn.execute(
                "INSERT INTO meta_kv(key,value,updated_at) VALUES('engine_breaker_latched',?1,?2)
                 ON CONFLICT(key) DO UPDATE SET value=excluded.value, updated_at=excluded.updated_at",
                params![if st.breaker_latched { "true" } else { "false" }, now],
            )?;
            Ok(())
        });
    }
}

pub fn generate_token_hex(engine_id: &str, pid: u32) -> String {
    let mut h = Sha3_256::new();
    h.update(engine_id.as_bytes());
    h.update(pid.to_le_bytes());
    h.update(Utc::now().timestamp_nanos_opt().unwrap_or(0).to_le_bytes());
    h.update(uuid::Uuid::new_v4().as_bytes());
    hex::encode(h.finalize())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

pub fn descriptor_path(root: &Path, engine_id: &str) -> PathBuf {
    root.join("engine-control")
        .join(format!("{engine_id}.json"))
}

fn audit_log_path(root: &Path, engine_id: &str) -> PathBuf {
    root.join("engine-control")
        .join(format!("{engine_id}-audit.jsonl"))
}

fn append_security_audit(root: &Path, engine_id: &str, ok: bool, event: &str) {
    let path = audit_log_path(root, engine_id);
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
        let row = serde_json::json!({
            "timestamp_ms": Utc::now().timestamp_millis(),
            "engine_id": engine_id,
            "ok": ok,
            "event": event,
        });
        let _ = writeln!(f, "{row}");
    }
}

#[cfg(windows)]
fn restrict_windows_owner_acl(path: &Path, is_dir: bool) {
    if let Ok(user) = std::env::var("USERNAME") {
        let trimmed = user.trim();
        if !trimmed.is_empty() {
            let grant = if is_dir {
                format!("{trimmed}:(OI)(CI)(F)")
            } else {
                format!("{trimmed}:(F)")
            };
            let _ = std::process::Command::new("icacls")
                .arg(path)
                .arg("/inheritance:r")
                .arg("/grant:r")
                .arg(&grant)
                .output();
        }
    }
}

pub fn write_descriptor(root: &Path, desc: &EngineControlDescriptor) -> Result<PathBuf> {
    let dir = root.join("engine-control");
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700))?;
    }
    #[cfg(windows)]
    restrict_windows_owner_acl(&dir, true);

    let path = descriptor_path(root, &desc.engine_id);
    let tmp = path.with_extension("tmp");
    let raw = serde_json::to_vec_pretty(desc)?;
    {
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&tmp)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            f.set_permissions(fs::Permissions::from_mode(0o600))?;
        }
        f.write_all(&raw)?;
        f.sync_all()?;
    }
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path)?;
    #[cfg(windows)]
    restrict_windows_owner_acl(&path, false);
    Ok(path)
}

/// Fail-closed response used for unauthenticated, malformed, oversized, or timed-out IPC errors.
/// Never claims `DORMANT`, `protective_stops_verified: true`, or `maintenance_ready: true`.
fn fail_closed_error_response(
    engine_id: &str,
    pid: u32,
    msg: String,
    now_ms: i64,
) -> EngineControlResponse {
    EngineControlResponse {
        ok: false,
        engine_id: engine_id.into(),
        pid,
        mode: "UNKNOWN".into(),
        emergency_suspended: true,
        breaker_latched: true,
        open_positions: 0,
        unresolved_intents: 0,
        protective_stops_verified: false,
        maintenance_ready: false,
        message: msg,
        timestamp_ms: now_ms,
        engine_ticks: 0,
        last_tick_ms: 0,
        pilot_active: false,
        entry_block_reason: "engine IPC request failed closed".into(),
        supervisor_pid: None,
        last_supervisor_heartbeat_ms: 0,
        supervisor_alive: false,
        active_pilot_session_id: None,
        account_masked: String::new(),
        pilot_session_remaining_secs: None,
        pilot_lease_remaining_secs: None,
        pilot_limits_summary: String::new(),
        equity_usd: None,
        drawdown_pct: None,
        daily_pnl_usd: "0".into(),
        session_pnl_usd: "0".into(),
        settled_fills_count: 0,
        settled_fees_usd: "0".into(),
        settled_funding_usd: "0".into(),
        recovery_status: "unknown".into(),
        controlled_close_requested: false,
        deployed_strategy_config_sha3: String::new(),
        deployed_risk_policy_sha3: String::new(),
        network: "unknown".into(),
        entries_paused: false,
        active_strategy_id: String::new(),
        active_regime: String::new(),
        recent_decisions: Vec::new(),
        tick_latency_ms: 0,
    }
}

/// Evaluates an authenticated request against the engine's authoritative state and monotonic nonce tracker.
pub fn handle_authenticated_request(
    expected_token_hex: &str,
    nonce_tracker: &mut BTreeMap<String, u64>,
    state: &mut EngineAuthoritativeState,
    req: &AuthenticatedEngineRequest,
    now_ms: i64,
) -> EngineControlResponse {
    let pid = std::process::id();
    let mk_resp = |ok: bool, msg: String, st: &EngineAuthoritativeState| EngineControlResponse {
        ok,
        engine_id: st.engine_id.clone(),
        pid,
        mode: st.mode.clone(),
        emergency_suspended: st.emergency_suspended,
        breaker_latched: st.breaker_latched,
        open_positions: st.open_positions,
        unresolved_intents: st.unresolved_intents,
        protective_stops_verified: st.protective_stops_verified,
        maintenance_ready: st.is_maintenance_ready(),
        message: msg,
        timestamp_ms: now_ms,
        engine_ticks: st.engine_ticks,
        last_tick_ms: st.last_tick_ms,
        pilot_active: st.active_pilot_session_id.is_some(),
        entry_block_reason: st.entry_block_reason.clone(),
        supervisor_pid: st.supervisor_pid,
        last_supervisor_heartbeat_ms: st.last_supervisor_heartbeat_ms,
        supervisor_alive: st.supervisor_alive,
        active_pilot_session_id: st.active_pilot_session_id.clone(),
        account_masked: st.account_masked.clone(),
        pilot_session_remaining_secs: st.pilot_session_remaining_secs,
        pilot_lease_remaining_secs: st.pilot_lease_remaining_secs,
        pilot_limits_summary: st.pilot_limits_summary.clone(),
        equity_usd: st.equity_usd.clone(),
        drawdown_pct: st.drawdown_pct.clone(),
        daily_pnl_usd: st.daily_pnl_usd.clone(),
        session_pnl_usd: st.session_pnl_usd.clone(),
        settled_fills_count: st.settled_fills_count,
        settled_fees_usd: st.settled_fees_usd.clone(),
        settled_funding_usd: st.settled_funding_usd.clone(),
        recovery_status: st.recovery_status.clone(),
        controlled_close_requested: st.controlled_close_requested,
        deployed_strategy_config_sha3: st.deployed_strategy_config_sha3.clone(),
        deployed_risk_policy_sha3: st.deployed_risk_policy_sha3.clone(),
        network: st.network.clone(),
        entries_paused: st.entries_paused,
        active_strategy_id: st.active_strategy_id.clone(),
        active_regime: st.active_regime.clone(),
        recent_decisions: st.recent_decisions.clone(),
        tick_latency_ms: st.tick_latency_ms,
    };

    if !constant_time_eq(expected_token_hex.as_bytes(), req.token_hex.as_bytes()) {
        return fail_closed_error_response(
            &state.engine_id,
            pid,
            "Unauthorized engine IPC token".into(),
            now_ms,
        );
    }
    if (now_ms - req.issued_at_ms).abs() > MAX_IPC_CLOCK_SKEW_MS {
        return fail_closed_error_response(
            &state.engine_id,
            pid,
            "Stale IPC timestamp outside freshness window".into(),
            now_ms,
        );
    }
    let last_nonce = nonce_tracker.get(&state.engine_id).copied().unwrap_or(0);
    if req.nonce <= last_nonce {
        return fail_closed_error_response(
            &state.engine_id,
            pid,
            "Replayed or non-monotonic IPC nonce rejected".into(),
            now_ms,
        );
    }
    nonce_tracker.insert(state.engine_id.clone(), req.nonce);

    match &req.command {
        EngineControlCommand::Heartbeat => mk_resp(true, "heartbeat ok".into(), state),
        EngineControlCommand::SupervisorHeartbeat { supervisor_pid } => {
            if *supervisor_pid == 0 {
                return mk_resp(false, "Supervisor PID must be non-zero".into(), state);
            }
            let Some(expected_pid) = state.supervisor_pid else {
                return mk_resp(
                    false,
                    "Worker was not launched under WatchdogSupervisor (--supervisor-pid missing)"
                        .into(),
                    state,
                );
            };
            if expected_pid != *supervisor_pid {
                return mk_resp(
                    false,
                    format!("Supervisor PID mismatch: got {supervisor_pid}, bound {expected_pid}"),
                    state,
                );
            }
            state.last_supervisor_heartbeat_ms = now_ms;
            state.supervisor_alive = crate::watchdog::is_process_alive(*supervisor_pid);
            mk_resp(true, "supervisor heartbeat recorded".into(), state)
        }
        EngineControlCommand::GetState => mk_resp(true, "authoritative state".into(), state),
        EngineControlCommand::ValidatePolicy => mk_resp(
            true,
            format!(
                "certification={}",
                crate::live_gate::certification_summary()
            ),
            state,
        ),
        EngineControlCommand::RequestModeTransition {
            target_mode,
            reason,
        } => {
            let norm = target_mode.trim().to_ascii_uppercase();
            if matches!(norm.as_str(), "AWAKENED" | "GUARDIAN") {
                return mk_resp(
                    false,
                    format!(
                        "Mode '{norm}' refused: live execution blocked by PendingCertification ({reason})"
                    ),
                    state,
                );
            }
            if norm == "RESTRICTED_PILOT" {
                return mk_resp(
                    false,
                    "Use ActivateRestrictedPilot with verified limits, strategy digest, and verbatim owner consent"
                        .into(),
                    state,
                );
            }
            if state.emergency_suspended && norm != "SUSPENDED" {
                return mk_resp(
                    false,
                    "Emergency suspension active; cannot transition out of SUSPENDED".into(),
                    state,
                );
            }
            if matches!(
                norm.as_str(),
                "DORMANT" | "OBSERVATION" | "SIMULATION" | "SUSPENDED"
            ) {
                state.mode = norm.clone();
                mk_resp(true, format!("Transitioned to {norm}: {reason}"), state)
            } else {
                mk_resp(
                    false,
                    format!("Unsupported operational mode '{target_mode}'"),
                    state,
                )
            }
        }
        EngineControlCommand::ActivateRestrictedPilot {
            limits,
            owner_consent_statement,
            ..
        }
        | EngineControlCommand::ActivateAutonomousTestnet {
            limits,
            owner_consent_statement,
            ..
        } => {
            let is_testnet_cmd = matches!(
                req.command,
                EngineControlCommand::ActivateAutonomousTestnet { .. }
            );
            let label = if is_testnet_cmd {
                "autonomous Testnet"
            } else {
                "restricted pilot"
            };
            if state.emergency_suspended {
                return mk_resp(
                    false,
                    format!("Cannot activate {label} while emergency suspension is active"),
                    state,
                );
            }
            if state.breaker_latched {
                return mk_resp(
                    false,
                    format!("Cannot activate {label} while AEGIS breaker is latched"),
                    state,
                );
            }
            if state.unresolved_intents > 0 {
                return mk_resp(
                    false,
                    format!(
                        "Cannot activate {label} with {} unresolved intents",
                        state.unresolved_intents
                    ),
                    state,
                );
            }
            if !state.protective_stops_verified {
                return mk_resp(
                    false,
                    format!("Cannot activate {label}: protective stops not verified"),
                    state,
                );
            }
            if !state.supervisor_pid.is_some_and(|_| state.supervisor_alive) {
                return mk_resp(
                    false,
                    format!("Cannot activate {label}: active external WatchdogSupervisor required"),
                    state,
                );
            }
            if let Err(e) = limits.validate() {
                return mk_resp(false, format!("Invalid pilot limits: {e}"), state);
            }
            let expected_consent = if is_testnet_cmd {
                crate::live_gate::autonomous_testnet_consent_text(limits)
            } else {
                crate::live_gate::restricted_pilot_consent_text(limits)
            };
            if owner_consent_statement.trim() != expected_consent {
                return mk_resp(
                    false,
                    "Owner consent statement does not match required verbatim disclosure".into(),
                    state,
                );
            }
            mk_resp(
                true,
                format!("Preconditions verified for {label}; validating authorization"),
                state,
            )
        }
        EngineControlCommand::PauseNewEntries { reason } => {
            let clean = if reason.trim().is_empty() {
                "New entries paused by owner".to_string()
            } else {
                reason.trim().to_string()
            };
            state.entries_paused = true;
            state.entry_block_reason = format!("entries_paused: {clean}");
            mk_resp(true, format!("New entries paused: {clean}"), state)
        }
        EngineControlCommand::ResumeEntries { reason } => {
            if state.emergency_suspended {
                return mk_resp(
                    false,
                    "Cannot resume entries while emergency suspension is active".into(),
                    state,
                );
            }
            state.entries_paused = false;
            if state.entry_block_reason.starts_with("entries_paused:") {
                state.entry_block_reason.clear();
            }
            let note = if reason.trim().is_empty() {
                "owner resume".to_string()
            } else {
                reason.trim().to_string()
            };
            mk_resp(true, format!("New entries resumed: {note}"), state)
        }
        EngineControlCommand::RevokePilot { reason } => {
            state.active_pilot_session_id = None;
            state.pilot_session_remaining_secs = None;
            state.pilot_lease_remaining_secs = None;
            state.pilot_limits_summary.clear();
            if !state.emergency_suspended {
                state.mode = "OBSERVATION".into();
            }
            mk_resp(true, format!("Pilot grant revoked: {reason}"), state)
        }
        EngineControlCommand::EmergencySuspend { reason } => {
            state.emergency_suspended = true;
            state.active_pilot_session_id = None;
            state.pilot_session_remaining_secs = None;
            state.pilot_lease_remaining_secs = None;
            state.mode = "SUSPENDED".into();
            mk_resp(true, format!("Emergency suspended: {reason}"), state)
        }
        EngineControlCommand::ControlledCloseAndShutdown { confirmation } => {
            if confirmation.trim() != CONTROLLED_CLOSE_CONFIRMATION {
                return mk_resp(
                    false,
                    format!(
                        "ControlledCloseAndShutdown refused: confirmation must equal '{CONTROLLED_CLOSE_CONFIRMATION}'"
                    ),
                    state,
                );
            }
            state.active_pilot_session_id = None;
            state.pilot_session_remaining_secs = None;
            state.pilot_lease_remaining_secs = None;
            state.controlled_close_requested = true;
            if !state.emergency_suspended {
                state.mode = "CLOSING".into();
            }
            mk_resp(
                true,
                "Controlled reduce-only close & shutdown initiated".into(),
                state,
            )
        }
        EngineControlCommand::AuditedBreakerRearm {
            operator_id,
            reason,
            ..
        } => {
            if operator_id.trim().is_empty() || reason.trim().is_empty() {
                return mk_resp(
                    false,
                    "Operator ID and reason required for rearm".into(),
                    state,
                );
            }
            if state.emergency_suspended {
                return mk_resp(
                    false,
                    "Cannot rearm breaker during emergency suspension".into(),
                    state,
                );
            }
            state.breaker_latched = false;
            mk_resp(true, format!("Breaker rearmed by {operator_id}"), state)
        }
        EngineControlCommand::GetPositionProtection => {
            mk_resp(true, "protective status".into(), state)
        }
        EngineControlCommand::MaintenanceReadiness => mk_resp(
            true,
            format!("maintenance_ready={}", state.is_maintenance_ready()),
            state,
        ),
        EngineControlCommand::RenewPilotSupervision { session_id } => {
            if state.emergency_suspended {
                mk_resp(
                    false,
                    "Cannot renew operator supervision lease during emergency suspension".into(),
                    state,
                )
            } else if session_id.trim().is_empty()
                || state.active_pilot_session_id.as_deref() != Some(session_id.as_str())
            {
                mk_resp(
                    false,
                    "Pilot supervision renewal rejected: session_id mismatch or no active pilot session"
                        .into(),
                    state,
                )
            } else {
                mk_resp(
                    true,
                    "Supervision renewal request matches the active session".into(),
                    state,
                )
            }
        }
        EngineControlCommand::GracefulShutdown => {
            state.shutdown_requested = true;
            mk_resp(true, "Graceful shutdown acknowledged".into(), state)
        }
    }
}

enum BoundedReadOutcome {
    Line(String),
    Oversized,
    TimedOut,
    Malformed,
}

fn read_bounded_ipc_line(stream: &mut TcpStream) -> BoundedReadOutcome {
    let mut buf = Vec::with_capacity(512);
    let mut chunk = [0u8; 512];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => {
                if buf.is_empty() {
                    return BoundedReadOutcome::Malformed;
                }
                break;
            }
            Ok(n) => {
                for &b in &chunk[..n] {
                    if buf.len() as u64 >= MAX_ENGINE_IPC_BYTES {
                        return BoundedReadOutcome::Oversized;
                    }
                    buf.push(b);
                    if b == b'\n' {
                        return match String::from_utf8(buf) {
                            Ok(s) => BoundedReadOutcome::Line(s),
                            Err(_) => BoundedReadOutcome::Malformed,
                        };
                    }
                }
            }
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {
                return BoundedReadOutcome::TimedOut;
            }
            Err(_) => return BoundedReadOutcome::Malformed,
        }
    }
    match String::from_utf8(buf) {
        Ok(s) => BoundedReadOutcome::Line(s),
        Err(_) => BoundedReadOutcome::Malformed,
    }
}

pub struct EngineIpcServer {
    pub descriptor: EngineControlDescriptor,
    pub state: Arc<Mutex<EngineAuthoritativeState>>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl EngineIpcServer {
    pub fn start(root: &Path, engine_id: &str) -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let authority = EngineControlAuthority::new(engine_id, stop, None);
        Self::start_with_authority(root, authority)
    }

    pub fn start_with_authority(root: &Path, authority: EngineControlAuthority) -> Result<Self> {
        let engine_id = authority.snapshot().engine_id;
        let listener = TcpListener::bind("127.0.0.1:0").context("bind engine IPC listener")?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let pid = std::process::id();
        let desc = EngineControlDescriptor {
            schema_version: 1,
            engine_id: engine_id.clone(),
            pid,
            port,
            token_hex: generate_token_hex(&engine_id, pid),
            started_at_ms: Utc::now().timestamp_millis(),
        };
        write_descriptor(root, &desc)?;

        let state = authority.state.clone();
        let stop = authority.stop_flag.clone();
        let stop_clone = stop.clone();
        let nonces = Arc::new(Mutex::new(BTreeMap::new()));
        let active_clients = Arc::new(AtomicUsize::new(0));
        let token = desc.token_hex.clone();
        let audit_root = root.to_path_buf();

        let handle = std::thread::Builder::new()
            .name(format!("hydra-engine-ipc-{engine_id}"))
            .spawn(move || {
                while !stop_clone.load(Ordering::SeqCst) {
                    match listener.accept() {
                        Ok((mut stream, _)) => {
                            // CRITICAL (Windows 10054 fix): clear inherited non-blocking mode!
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

                            let prev = active_clients.fetch_add(1, Ordering::SeqCst);
                            if prev >= MAX_CONCURRENT_IPC_CLIENTS {
                                active_clients.fetch_sub(1, Ordering::SeqCst);
                                let resp = fail_closed_error_response(
                                    &engine_id,
                                    pid,
                                    "Engine IPC concurrency ceiling exceeded".into(),
                                    Utc::now().timestamp_millis(),
                                );
                                if let Ok(raw) = serde_json::to_string(&resp) {
                                    let _ = stream.write_all(raw.as_bytes());
                                    let _ = stream.write_all(b"\n");
                                    let _ = stream.flush();
                                    let _ = stream.shutdown(Shutdown::Write);
                                }
                                continue;
                            }

                            let auth_c = authority.clone();
                            let nonces_c = nonces.clone();
                            let token_c = token.clone();
                            let eid_c = engine_id.clone();
                            let aroot_c = audit_root.clone();
                            let stop_c = stop_clone.clone();
                            let active_c = active_clients.clone();

                            std::thread::spawn(move || {
                                let resp = match read_bounded_ipc_line(&mut stream) {
                                    BoundedReadOutcome::Oversized => {
                                        append_security_audit(&aroot_c, &eid_c, false, "oversized_frame");
                                        fail_closed_error_response(
                                            &eid_c,
                                            pid,
                                            "Oversized engine IPC request rejected".into(),
                                            Utc::now().timestamp_millis(),
                                        )
                                    }
                                    BoundedReadOutcome::TimedOut => {
                                        append_security_audit(&aroot_c, &eid_c, false, "read_timeout");
                                        fail_closed_error_response(
                                            &eid_c,
                                            pid,
                                            "Engine IPC request timed out".into(),
                                            Utc::now().timestamp_millis(),
                                        )
                                    }
                                    BoundedReadOutcome::Malformed => {
                                        append_security_audit(&aroot_c, &eid_c, false, "malformed_frame");
                                        fail_closed_error_response(
                                            &eid_c,
                                            pid,
                                            "Malformed engine IPC JSON".into(),
                                            Utc::now().timestamp_millis(),
                                        )
                                    }
                                    BoundedReadOutcome::Line(line) => {
                                        match serde_json::from_str::<AuthenticatedEngineRequest>(
                                            line.trim(),
                                        ) {
                                            Ok(req) => {
                                                let mut ng = nonces_c.lock().unwrap();
                                                let mut st = auth_c.state.lock().unwrap();
                                                let now_ms = Utc::now().timestamp_millis();
                                                let mut r = handle_authenticated_request(
                                                    &token_c,
                                                    &mut ng,
                                                    &mut st,
                                                    &req,
                                                    now_ms,
                                                );
                                                let activation_params = match (r.ok, &req.command) {
                                                    (
                                                        true,
                                                        EngineControlCommand::ActivateRestrictedPilot {
                                                            limits,
                                                            owner_consent_statement,
                                                            expected_strategy_config_sha3,
                                                            expected_risk_policy_sha3,
                                                        },
                                                    ) => Some((
                                                        false,
                                                        limits,
                                                        owner_consent_statement,
                                                        expected_strategy_config_sha3,
                                                        expected_risk_policy_sha3,
                                                    )),
                                                    (
                                                        true,
                                                        EngineControlCommand::ActivateAutonomousTestnet {
                                                            limits,
                                                            owner_consent_statement,
                                                            expected_strategy_config_sha3,
                                                            expected_risk_policy_sha3,
                                                        },
                                                    ) => Some((
                                                        true,
                                                        limits,
                                                        owner_consent_statement,
                                                        expected_strategy_config_sha3,
                                                        expected_risk_policy_sha3,
                                                    )),
                                                    _ => None,
                                                };
                                                let (need_persist, shut) = if let Some((
                                                    is_testnet_cmd,
                                                    limits,
                                                    owner_consent_statement,
                                                    expected_strategy_config_sha3,
                                                    expected_risk_policy_sha3,
                                                )) = activation_params
                                                {
                                                    let handler_opt = if is_testnet_cmd {
                                                        auth_c
                                                            .testnet_activator
                                                            .lock()
                                                            .unwrap()
                                                            .clone()
                                                    } else {
                                                        auth_c
                                                            .pilot_activator
                                                            .lock()
                                                            .unwrap()
                                                            .clone()
                                                    };
                                                    drop(st);
                                                    drop(ng);
                                                    let target_mode = if is_testnet_cmd {
                                                        "AUTONOMOUS_TESTNET"
                                                    } else {
                                                        "RESTRICTED_PILOT"
                                                    };
                                                    let mode_desc = if is_testnet_cmd {
                                                        "Autonomous Testnet sandbox"
                                                    } else {
                                                        "Restricted monitored mainnet pilot"
                                                    };
                                                    if let Some(handler) = handler_opt {
                                                        match (handler)(
                                                            limits,
                                                            owner_consent_statement,
                                                            expected_strategy_config_sha3,
                                                            expected_risk_policy_sha3,
                                                            now_ms,
                                                        ) {
                                                            Ok(grant) => {
                                                                let mut st =
                                                                    auth_c.state.lock().unwrap();
                                                                let sup_ok = st.supervisor_pid.is_some_and(
                                                                    |spid| {
                                                                        st.supervisor_alive
                                                                            && crate::watchdog::is_process_alive(spid)
                                                                    },
                                                                );
                                                                if st.emergency_suspended
                                                                    || st.breaker_latched
                                                                    || st.unresolved_intents > 0
                                                                    || !st.protective_stops_verified
                                                                    || st.controlled_close_requested
                                                                    || st.shutdown_requested
                                                                    || !sup_ok
                                                                {
                                                                    r.ok = false;
                                                                    r.pilot_active = false;
                                                                    r.active_pilot_session_id =
                                                                        None;
                                                                    r.message = format!("{mode_desc} activation refused: engine state changed during verification (fail-closed)");
                                                                } else {
                                                                    let sid = grant
                                                                        .session_id()
                                                                        .to_string();
                                                                    let masked = crate::treasury::mask_address(
                                                                        grant.account_address(),
                                                                    );
                                                                    let lim = grant.limits();
                                                                    let lim_sum = format!(
                                                                        "cap=${} order=${} pos=${} agg=${} maxPos={} lev={}x dLoss=${} sLoss=${}",
                                                                        lim.max_allocated_capital_usd.normalize(),
                                                                        lim.max_order_notional_usd.normalize(),
                                                                        lim.max_position_notional_usd.unwrap_or(lim.max_order_notional_usd).normalize(),
                                                                        lim.max_aggregate_exposure_usd.normalize(),
                                                                        lim.max_concurrent_positions,
                                                                        lim.max_leverage.normalize(),
                                                                        lim.max_daily_loss_usd.normalize(),
                                                                        lim.max_session_loss_usd.normalize(),
                                                                    );
                                                                    st.active_pilot_session_id =
                                                                        Some(sid.clone());
                                                                    st.mode =
                                                                        target_mode.into();
                                                                    st.account_masked =
                                                                        masked.clone();
                                                                    st.pilot_limits_summary =
                                                                        lim_sum.clone();
                                                                    st.entry_block_reason.clear();
                                                                    st.entries_paused = false;
                                                                    st.pilot_session_remaining_secs =
                                                                        Some(
                                                                            grant
                                                                                .session_expires_at_ms()
                                                                                .saturating_sub(now_ms)
                                                                                .max(0)
                                                                                / 1_000,
                                                                        );
                                                                    st.pilot_lease_remaining_secs =
                                                                        Some(
                                                                            grant
                                                                                .supervision_expires_at_ms()
                                                                                .saturating_sub(now_ms)
                                                                                .max(0)
                                                                                / 1_000,
                                                                        );
                                                                    auth_c.pilot.set_entries_paused(false, None);
                                                                    auth_c.pilot.attach(grant);
                                                                    r.ok = true;
                                                                    r.mode = st.mode.clone();
                                                                    r.pilot_active = true;
                                                                    r.entries_paused = false;
                                                                    r.active_pilot_session_id =
                                                                        Some(sid.clone());
                                                                    r.account_masked = masked;
                                                                    r.pilot_limits_summary =
                                                                        lim_sum;
                                                                    r.entry_block_reason.clear();
                                                                    r.pilot_session_remaining_secs =
                                                                        st.pilot_session_remaining_secs;
                                                                    r.pilot_lease_remaining_secs =
                                                                        st.pilot_lease_remaining_secs;
                                                                    r.message = format!(
                                                                        "{mode_desc} activated (session={sid})"
                                                                    );
                                                                }
                                                                (false, st.shutdown_requested)
                                                            }
                                                            Err(e) => {
                                                                r.ok = false;
                                                                r.pilot_active = false;
                                                                r.active_pilot_session_id = None;
                                                                r.message = format!(
                                                                    "{mode_desc} activation refused: {e:#}"
                                                                );
                                                                let st =
                                                                    auth_c.state.lock().unwrap();
                                                                (false, st.shutdown_requested)
                                                            }
                                                        }
                                                    } else {
                                                        r.ok = false;
                                                        r.pilot_active = false;
                                                        r.message = format!("{mode_desc} activation refused: worker not started for this network/pilot mode");
                                                        let st = auth_c.state.lock().unwrap();
                                                        (false, st.shutdown_requested)
                                                    }
                                                } else {
                                                    // Authority effects are applied to the live grant itself so the
                                                    // acknowledgment reflects actual engine acceptance.
                                                    match &req.command {
                                                        EngineControlCommand::SupervisorHeartbeat {
                                                            ..
                                                        } if r.ok => {
                                                            auth_c.pilot.set_supervisor_status(
                                                                true,
                                                                st.supervisor_alive,
                                                                None,
                                                            );
                                                        }
                                                        EngineControlCommand::PauseNewEntries {
                                                            reason,
                                                        } if r.ok => {
                                                            auth_c.pilot.set_entries_paused(
                                                                true,
                                                                Some(reason.clone()),
                                                            );
                                                            r.entries_paused = true;
                                                        }
                                                        EngineControlCommand::ResumeEntries {
                                                            ..
                                                        } if r.ok => {
                                                            auth_c.pilot.set_entries_paused(
                                                                false,
                                                                None,
                                                            );
                                                            r.entries_paused = false;
                                                        }
                                                        EngineControlCommand::RevokePilot {
                                                            reason,
                                                        } if r.ok => {
                                                            auth_c.pilot.revoke(reason);
                                                            st.active_pilot_session_id = None;
                                                            r.pilot_active = false;
                                                            r.active_pilot_session_id = None;
                                                        }
                                                        EngineControlCommand::ControlledCloseAndShutdown {
                                                            ..
                                                        } if r.ok => {
                                                            auth_c.pilot.revoke("controlled close and shutdown");
                                                            st.active_pilot_session_id = None;
                                                            r.pilot_active = false;
                                                            r.active_pilot_session_id = None;
                                                            r.controlled_close_requested = true;
                                                        }
                                                        EngineControlCommand::RenewPilotSupervision { session_id } if r.ok => {
                                                            match auth_c.pilot.renew(session_id, now_ms) {
                                                                Ok(exp) => {
                                                                    st.last_supervision_renewed_ms = now_ms;
                                                                    st.pilot_lease_remaining_secs = Some(exp.saturating_sub(now_ms).max(0) / 1_000);
                                                                    r.pilot_lease_remaining_secs = st.pilot_lease_remaining_secs;
                                                                    r.message = format!(
                                                                        "Operator supervision lease renewed on live grant (expires_at_ms={exp})"
                                                                    );
                                                                }
                                                                Err(e) => {
                                                                    r.ok = false;
                                                                    r.message = format!("Pilot supervision renewal rejected by engine: {e}");
                                                                }
                                                            }
                                                        }
                                                        EngineControlCommand::EmergencySuspend { .. } if r.ok => {
                                                            auth_c.pilot.set_emergency_suspended(true);
                                                            auth_c.pilot.revoke("emergency suspension via authenticated IPC");
                                                            st.active_pilot_session_id = None;
                                                            r.pilot_active = false;
                                                            r.active_pilot_session_id = None;
                                                        }
                                                        EngineControlCommand::AuditedBreakerRearm {
                                                            reset_equity_peak,
                                                            ..
                                                        } if r.ok => {
                                                            if let Some(ref db) = auth_c.storage {
                                                                let _ = db.with_conn(|c| {
                                                                    c.execute(
                                                                        "DELETE FROM meta_kv WHERE key='aegis_breaker_latched_reason'",
                                                                        [],
                                                                    )?;
                                                                    if *reset_equity_peak {
                                                                        c.execute(
                                                                            "DELETE FROM meta_kv WHERE key='aegis_high_water_equity_usd'",
                                                                            [],
                                                                        )?;
                                                                    }
                                                                    Ok::<(), rusqlite::Error>(())
                                                                });
                                                            }
                                                        }
                                                        _ => {}
                                                    }
                                                    let need_persist = matches!(
                                                        req.command,
                                                        EngineControlCommand::EmergencySuspend { .. }
                                                            | EngineControlCommand::RequestModeTransition { .. }
                                                            | EngineControlCommand::AuditedBreakerRearm { .. }
                                                            | EngineControlCommand::RevokePilot { .. }
                                                            | EngineControlCommand::ControlledCloseAndShutdown { .. }
                                                    );
                                                    let shut = st.shutdown_requested;
                                                    drop(st);
                                                    drop(ng);
                                                    (need_persist, shut)
                                                };
                                                if need_persist {
                                                    auth_c.persist_state();
                                                }
                                                append_security_audit(
                                                    &aroot_c,
                                                    &eid_c,
                                                    r.ok,
                                                    &r.message,
                                                );
                                                if shut {
                                                    stop_c.store(true, Ordering::SeqCst);
                                                }
                                                r
                                            }
                                            Err(e) => {
                                                append_security_audit(
                                                    &aroot_c,
                                                    &eid_c,
                                                    false,
                                                    "malformed_json",
                                                );
                                                fail_closed_error_response(
                                                    &eid_c,
                                                    pid,
                                                    format!("Malformed engine IPC JSON: {e}"),
                                                    Utc::now().timestamp_millis(),
                                                )
                                            }
                                        }
                                    }
                                };
                                if let Ok(raw) = serde_json::to_string(&resp) {
                                    let _ = stream.write_all(raw.as_bytes());
                                    let _ = stream.write_all(b"\n");
                                    let _ = stream.flush();
                                    let _ = stream.shutdown(Shutdown::Write);
                                }
                                active_c.fetch_sub(1, Ordering::SeqCst);
                            });
                        }
                        Err(ref e) if e.kind() == ErrorKind::WouldBlock => {
                            std::thread::sleep(Duration::from_millis(10));
                        }
                        Err(_) => break,
                    }
                }
            })?;

        Ok(Self {
            descriptor: desc,
            state,
            stop,
            handle: Some(handle),
        })
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for EngineIpcServer {
    fn drop(&mut self) {
        self.stop();
    }
}

pub struct EngineIpcClient;

static LAST_CLIENT_NONCE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl EngineIpcClient {
    /// Strictly increasing per-process nonce derived from microsecond wall clock so independent
    /// owner clients (cockpit, watchdog, CLI) remain monotonic against the engine's shared tracker.
    pub fn next_nonce() -> u64 {
        let now_us = Utc::now().timestamp_micros().max(1) as u64;
        let mut prev = LAST_CLIENT_NONCE.load(Ordering::SeqCst);
        loop {
            let next = now_us.max(prev + 1);
            match LAST_CLIENT_NONCE.compare_exchange(prev, next, Ordering::SeqCst, Ordering::SeqCst)
            {
                Ok(_) => return next,
                Err(cur) => prev = cur,
            }
        }
    }

    pub fn send_command(
        root: &Path,
        engine_id: &str,
        nonce: u64,
        command: EngineControlCommand,
    ) -> Result<EngineControlResponse> {
        Self::send_command_for_worker(root, engine_id, nonce, command, None)
    }

    pub(crate) fn send_command_for_worker(
        root: &Path,
        engine_id: &str,
        nonce: u64,
        command: EngineControlCommand,
        expected_pid: Option<u32>,
    ) -> Result<EngineControlResponse> {
        let p = descriptor_path(root, engine_id);
        let desc: EngineControlDescriptor = serde_json::from_str(&fs::read_to_string(&p)?)?;
        ensure!(
            expected_pid.is_none_or(|pid| desc.pid == pid),
            "The worker changed before activation was sent. Review and approve the session again."
        );
        let req = AuthenticatedEngineRequest {
            token_hex: desc.token_hex,
            nonce,
            issued_at_ms: Utc::now().timestamp_millis(),
            command,
        };
        Self::send_raw(desc.port, &req)
    }

    pub fn send_raw(port: u16, req: &AuthenticatedEngineRequest) -> Result<EngineControlResponse> {
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse()?;
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(2))?;
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(2)))?;
        let raw = serde_json::to_string(req)?;
        stream.write_all(raw.as_bytes())?;
        stream.write_all(b"\n")?;
        stream.flush()?;
        let mut limited = BufReader::new(stream).take(MAX_ENGINE_IPC_BYTES + 1);
        let mut line = String::new();
        let n = limited.read_line(&mut line)?;
        ensure!(
            (n as u64) <= MAX_ENGINE_IPC_BYTES,
            "response exceeded MAX_ENGINE_IPC_BYTES"
        );
        ensure!(!line.trim().is_empty(), "empty IPC response");
        Ok(serde_json::from_str(line.trim())?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn worker_bound_command_refuses_a_changed_destination_before_send() {
        let dir = tempfile::tempdir().unwrap();
        let _server = EngineIpcServer::start(dir.path(), "worker-bound").unwrap();
        let nonce = EngineIpcClient::next_nonce();
        let result = EngineIpcClient::send_command_for_worker(
            dir.path(),
            "worker-bound",
            nonce,
            EngineControlCommand::GetState,
            Some(0),
        );
        assert!(result.unwrap_err().to_string().contains("worker changed"));
        let state = EngineIpcClient::send_command_for_worker(
            dir.path(),
            "worker-bound",
            nonce,
            EngineControlCommand::GetState,
            Some(std::process::id()),
        )
        .unwrap();
        assert!(state.ok);
    }

    #[test]
    fn authenticated_engine_ipc_enforces_tokens_nonces_oversized_bounds_and_live_mode_blocks() {
        let dir = tempfile::tempdir().unwrap();
        let mut srv = EngineIpcServer::start(dir.path(), "main-engine").unwrap();
        let port = srv.descriptor.port;

        // 1. Wrong token rejected AND fails closed (never reports healthy/ready)
        let bad = AuthenticatedEngineRequest {
            token_hex: "0000".into(),
            nonce: 1,
            issued_at_ms: Utc::now().timestamp_millis(),
            command: EngineControlCommand::Heartbeat,
        };
        let r_bad = EngineIpcClient::send_raw(port, &bad).unwrap();
        assert!(!r_bad.ok);
        assert!(r_bad.message.contains("Unauthorized"));
        assert_eq!(r_bad.mode, "UNKNOWN");
        assert!(!r_bad.protective_stops_verified);
        assert!(!r_bad.maintenance_ready);
        assert!(r_bad.emergency_suspended);

        // 2. Valid request for AWAKENED transition is refused by PendingCertification
        let r_live = EngineIpcClient::send_command(
            dir.path(),
            "main-engine",
            1,
            EngineControlCommand::RequestModeTransition {
                target_mode: "AWAKENED".into(),
                reason: "test".into(),
            },
        )
        .unwrap();
        assert!(!r_live.ok);
        assert!(r_live.message.contains("PendingCertification"));

        // 3. Replay with same nonce=1 rejected cleanly and fails closed
        let r_replay = EngineIpcClient::send_command(
            dir.path(),
            "main-engine",
            1,
            EngineControlCommand::GetState,
        )
        .unwrap();
        assert!(!r_replay.ok);
        assert!(r_replay.message.contains("nonce"));
        assert!(!r_replay.maintenance_ready);

        // 4. Valid EmergencySuspend + GracefulShutdown succeed cleanly
        let r_susp = EngineIpcClient::send_command(
            dir.path(),
            "main-engine",
            2,
            EngineControlCommand::EmergencySuspend {
                reason: "operator test".into(),
            },
        )
        .unwrap();
        assert!(r_susp.ok);
        assert!(r_susp.emergency_suspended);
        assert_eq!(r_susp.mode, "SUSPENDED");

        // 5. Oversized payload (> 16 KiB) rejected before parsing, fail closed
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let mut raw_s = TcpStream::connect(addr).unwrap();
        raw_s
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let huge = format!("{}\n", "x".repeat(20_000));
        raw_s.write_all(huge.as_bytes()).unwrap();
        let _ = raw_s.flush();
        let mut line = String::new();
        BufReader::new(raw_s).read_line(&mut line).unwrap();
        let parsed: EngineControlResponse = serde_json::from_str(line.trim()).unwrap();
        assert!(!parsed.ok);
        assert!(parsed.message.contains("Oversized"));
        assert!(!parsed.protective_stops_verified);
        assert!(!parsed.maintenance_ready);

        let r_stop = EngineIpcClient::send_command(
            dir.path(),
            "main-engine",
            3,
            EngineControlCommand::GracefulShutdown,
        )
        .unwrap();
        assert!(r_stop.ok);
        srv.stop();
    }

    #[test]
    fn fragmented_slow_concurrent_requests_and_storage_authority_work_without_reset() {
        let dir = tempfile::tempdir().unwrap();
        let storage = crate::storage::Storage::open(dir.path().join("eng_ipc.db")).unwrap();
        storage
            .with_conn(crate::storage::schema::run_migrations)
            .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let auth = EngineControlAuthority::new("auth-eng", stop.clone(), Some(storage.clone()));
        let mut srv = EngineIpcServer::start_with_authority(dir.path(), auth.clone()).unwrap();
        let port = srv.descriptor.port;
        let token = srv.descriptor.token_hex.clone();

        // 1. Slow peer holding an incomplete frame does not block concurrent EmergencySuspend
        let addr: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();
        let mut slow = TcpStream::connect(addr).unwrap();
        slow.write_all(b"{\"token_hex\":\"partial\"").unwrap();
        slow.flush().unwrap();

        let susp = EngineIpcClient::send_command(
            dir.path(),
            "auth-eng",
            1,
            EngineControlCommand::EmergencySuspend {
                reason: "slow-peer concurrency test".into(),
            },
        )
        .unwrap();
        assert!(susp.ok && susp.emergency_suspended);
        assert!(auth.is_emergency_suspended());
        let saved_susp: String = storage.with_conn(|c| {
            c.query_row(
                "SELECT value FROM meta_kv WHERE key='engine_emergency_suspended'",
                [],
                |r| r.get(0),
            )
            .unwrap()
        });
        assert_eq!(saved_susp, "true");

        // 2. Fragmented multi-chunk request succeeds reliably
        let mut frag = TcpStream::connect(addr).unwrap();
        frag.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
        let req_json = serde_json::to_string(&AuthenticatedEngineRequest {
            token_hex: token.clone(),
            nonce: 2,
            issued_at_ms: Utc::now().timestamp_millis(),
            command: EngineControlCommand::GetState,
        })
        .unwrap()
            + "\n";
        for chunk in req_json.as_bytes().chunks(13) {
            frag.write_all(chunk).unwrap();
            frag.flush().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut f_line = String::new();
        BufReader::new(frag).read_line(&mut f_line).unwrap();
        let f_resp: EngineControlResponse = serde_json::from_str(f_line.trim()).unwrap();
        assert!(f_resp.ok && f_resp.emergency_suspended);

        // 3. Parallel burst of 20 bad-token requests completes with 0 socket resets
        std::thread::scope(|s| {
            for i in 0..20u64 {
                s.spawn(move || {
                    let r = EngineIpcClient::send_raw(
                        port,
                        &AuthenticatedEngineRequest {
                            token_hex: format!("bad-{i}"),
                            nonce: 1,
                            issued_at_ms: Utc::now().timestamp_millis(),
                            command: EngineControlCommand::Heartbeat,
                        },
                    )
                    .expect("no WSAECONNRESET 10054 under parallel load");
                    assert!(!r.ok);
                    assert_eq!(r.mode, "UNKNOWN");
                });
            }
        });

        drop(slow);
        let r_stop = EngineIpcClient::send_command(
            dir.path(),
            "auth-eng",
            3,
            EngineControlCommand::GracefulShutdown,
        )
        .unwrap();
        assert!(r_stop.ok);
        assert!(stop.load(Ordering::SeqCst));
        srv.stop();
    }
}
