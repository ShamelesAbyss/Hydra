//! Native LEVIATHAN TREASURY settings tab, THE OFFERING onboarding ritual,
//! truthful 12-metric portfolio surface, and Awakening the Beast operational controls.
//!
//! Private keys are masked in the UI, scrubbed immediately after OS-protected storage,
//! and never transmitted over any network call or emitted to logs/telemetry.

use crate::{
    telemetry::{self, TelemetrySnapshot},
    treasury::{
        self, CapabilityStage, GateState, HyperliquidVerification, MetricProvenance,
        OperationalMode, ProtectionBackend, ReadinessReport, TradingNetwork,
        TreasuryPortfolioSummary, TreasuryProfile, TreasuryStore, WalletDiscoverySnapshot,
        AUTONOMOUS_CAPABILITIES, OFFERING_ACKNOWLEDGMENT,
    },
};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, RichText, Sense, Shape, Stroke, Vec2};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

const SURFACE: Color32 = Color32::from_rgb(13, 16, 29);
const DEEP: Color32 = Color32::from_rgb(8, 10, 20);
const TEXT: Color32 = Color32::from_rgb(224, 236, 246);
const MUTED: Color32 = Color32::from_rgb(142, 150, 178);
const AMETHYST: Color32 = Color32::from_rgb(184, 122, 255);
const GOLD: Color32 = Color32::from_rgb(245, 194, 92);
const EMERALD: Color32 = Color32::from_rgb(58, 232, 165);
const NEXUS_BLUE: Color32 = Color32::from_rgb(73, 151, 255);
const CYAN: Color32 = Color32::from_rgb(54, 205, 245);
const CRIMSON: Color32 = Color32::from_rgb(247, 95, 105);

#[derive(Clone, Copy, PartialEq, Eq)]
enum TreasurySection {
    Offering,
    Portfolio,
    Awakening,
    Testnet,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TreasuryEvents {
    /// True when genuine wallet configuration or venue verification just succeeded.
    pub offering_illuminated: bool,
    /// True when emergency suspension was triggered this frame.
    pub emergency_suspended: bool,
    pub open_activation: bool,
}

pub struct TreasuryWorkspace {
    active_network: TradingNetwork,
    store: Option<TreasuryStore>,
    profile: Option<TreasuryProfile>,
    has_protected_key: bool,
    section: TreasurySection,

    // Onboarding / replacement inputs (masked; scrubbed on save/cancel/drop).
    wallet_address_input: String,
    private_key_input: String,
    reveal_key: bool,
    risk_ack_checked: bool,
    wallet_auth_checked: bool,
    replacing_credentials: bool,
    confirm_removal: bool,

    // Operational mode & background verification + discovery.
    mode: OperationalMode,
    mode_notice: Option<String>,
    status_message: Option<String>,
    error_message: Option<String>,
    verify_rx: Option<Receiver<Result<WalletDiscoverySnapshot, String>>>,
    verification_error: Option<String>,
    verification: Option<HyperliquidVerification>,
    last_discovery: Option<WalletDiscoverySnapshot>,
    integrity_verified: bool,
    testnet_probe_rx: Option<Receiver<Result<String, String>>>,
    testnet_probe_summary: Option<String>,
    testnet_probe_error: Option<String>,

    // Strategy config selection & historical OOS qualification -> TrustStore.
    strategy_config_path: String,
    loaded_strategy_cfg: Option<(crate::fang_engine::UnifiedStrategyConfig, String)>,
    strategy_config_error: Option<String>,
    qualify_dataset_path: String,
    qualify_rx: Option<Receiver<Result<String, String>>>,
    qualify_summary: Option<String>,
    qualify_error: Option<String>,

    // Bounded owner-confirmed Hyperliquid Testnet functional proof (scrubbed immediately).
    testnet_wallet_input: String,
    testnet_key_input: String,
    testnet_reveal_key: bool,
    testnet_symbol_input: String,
    testnet_notional_input: String,
    testnet_confirm_checked: bool,
    testnet_qualify_rx: Option<Receiver<Result<String, String>>>,
    testnet_qualify_summary: Option<String>,
    testnet_qualify_error: Option<String>,

    // Cached TrustStore readiness refreshed off the GUI thread to avoid per-frame DPAPI/disk stalls.
    trusted_cache: Option<(String, Instant, crate::trusted_evidence::TrustedReadiness)>,
    trusted_rx: Option<Receiver<(String, crate::trusted_evidence::TrustedReadiness)>>,
    trusted_in_flight: bool,
}

impl Default for TreasuryWorkspace {
    fn default() -> Self {
        let active_network = TradingNetwork::Testnet;
        let store = TreasuryStore::default_store_for(active_network).ok();
        let (profile, has_key, init_err) = match &store {
            Some(s) => match s.load_profile() {
                Ok(p) => (p, s.has_protected_key(), None),
                Err(e) => (
                    None,
                    s.has_protected_key(),
                    Some(telemetry::redact_diagnostic(&format!("{e:#}"))),
                ),
            },
            None => (
                None,
                false,
                Some("OS state directory unavailable for Treasury credential storage.".into()),
            ),
        };
        let mode = if profile.as_ref().is_some_and(|p| p.emergency_suspended) {
            OperationalMode::Suspended
        } else {
            OperationalMode::Dormant
        };
        let wallet_address_input = profile
            .as_ref()
            .map(|p| p.dedicated_wallet_address.clone())
            .unwrap_or_default();
        let risk_ack_checked = profile.as_ref().is_some_and(|p| p.risk_acknowledged);
        let wallet_auth_checked = profile.as_ref().is_some_and(|p| p.wallet_authorized);

        Self {
            active_network,
            store,
            profile,
            has_protected_key: has_key,
            section: TreasurySection::Offering,
            wallet_address_input,
            private_key_input: String::new(),
            reveal_key: false,
            risk_ack_checked,
            wallet_auth_checked,
            replacing_credentials: false,
            confirm_removal: false,
            mode,
            mode_notice: None,
            status_message: None,
            error_message: init_err,
            verify_rx: None,
            verification_error: None,
            verification: None,
            last_discovery: None,
            integrity_verified: false,
            testnet_probe_rx: None,
            testnet_probe_summary: None,
            testnet_probe_error: None,
            strategy_config_path: String::new(),
            loaded_strategy_cfg: None,
            strategy_config_error: None,
            qualify_dataset_path: String::new(),
            qualify_rx: None,
            qualify_summary: None,
            qualify_error: None,
            testnet_wallet_input: String::new(),
            testnet_key_input: String::new(),
            testnet_reveal_key: false,
            testnet_symbol_input: "BTC".into(),
            testnet_notional_input: "12".into(),
            testnet_confirm_checked: false,
            testnet_qualify_rx: None,
            testnet_qualify_summary: None,
            testnet_qualify_error: None,
            trusted_cache: None,
            trusted_rx: None,
            trusted_in_flight: false,
        }
    }
}

impl Drop for TreasuryWorkspace {
    fn drop(&mut self) {
        scrub_string(&mut self.private_key_input);
        scrub_string(&mut self.testnet_key_input);
    }
}

fn scrub_string(s: &mut String) {
    // SAFETY: zeroing UTF-8 buffer with ASCII NUL bytes keeps valid UTF-8 before clear.
    unsafe {
        for b in s.as_bytes_mut() {
            std::ptr::write_volatile(b, 0);
        }
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    s.clear();
}

impl TreasuryWorkspace {
    pub fn active_network(&self) -> TradingNetwork {
        self.active_network
    }

    /// Switches between isolated Testnet and Mainnet credential vaults cleanly,
    /// scrubbing any unsaved private key buffer and resetting venue discovery state.
    pub fn set_network(&mut self, network: TradingNetwork) {
        if self.active_network == network {
            return;
        }
        self.active_network = network;
        scrub_string(&mut self.private_key_input);
        self.reveal_key = false;
        self.replacing_credentials = false;
        self.confirm_removal = false;
        self.verify_rx = None;
        self.verification_error = None;
        self.verification = None;
        self.last_discovery = None;
        self.integrity_verified = false;
        self.store = TreasuryStore::default_store_for(network).ok();
        let (profile, has_key, init_err) = match &self.store {
            Some(s) => match s.load_profile() {
                Ok(p) => (p, s.has_protected_key(), None),
                Err(e) => (
                    None,
                    s.has_protected_key(),
                    Some(telemetry::redact_diagnostic(&format!("{e:#}"))),
                ),
            },
            None => (
                None,
                false,
                Some("OS state directory unavailable for Treasury credential storage.".into()),
            ),
        };
        self.profile = profile;
        self.has_protected_key = has_key;
        self.error_message = init_err;
        self.status_message = Some(format!(
            "Switched Treasury vault to {} (isolated credentials & wallet scope).",
            network.label()
        ));
        self.mode = if self.profile.as_ref().is_some_and(|p| p.emergency_suspended) {
            OperationalMode::Suspended
        } else {
            OperationalMode::Dormant
        };
        self.wallet_address_input = self
            .profile
            .as_ref()
            .map(|p| p.dedicated_wallet_address.clone())
            .unwrap_or_default();
        self.risk_ack_checked = self.profile.as_ref().is_some_and(|p| p.risk_acknowledged);
        self.wallet_auth_checked = self.profile.as_ref().is_some_and(|p| p.wallet_authorized);
    }

    pub fn discovered_available_capital_usd(&self) -> Option<rust_decimal::Decimal> {
        self.verification
            .as_ref()
            .map(|v| v.account_equity_usd.min(v.withdrawable_collateral_usd))
    }

    pub fn wallet_discovery(&self) -> Option<&WalletDiscoverySnapshot> {
        self.last_discovery.as_ref()
    }

    pub fn discovered_instrument_count(&self) -> usize {
        self.last_discovery
            .as_ref()
            .map_or(0, |discovery| discovery.instruments.len())
    }

    pub fn trigger_active_wallet_discovery(&mut self, ctx: &egui::Context) {
        if let Some(p) = self.profile.clone() {
            if self.verify_rx.is_none() {
                self.start_hyperliquid_verification(&p, ctx);
            }
        }
    }

    pub fn set_selected_strategy_artifact(
        &mut self,
        path: &std::path::Path,
        cfg: crate::fang_engine::UnifiedStrategyConfig,
        sha3: String,
    ) {
        self.strategy_config_path = path.display().to_string();
        self.loaded_strategy_cfg = Some((cfg, sha3));
        self.strategy_config_error = None;
    }

    pub fn mode(&self) -> OperationalMode {
        self.mode
    }
    pub fn is_suspended(&self) -> bool {
        self.mode == OperationalMode::Suspended
            || self.profile.as_ref().is_some_and(|p| p.emergency_suspended)
    }
    pub fn is_wallet_configured(&self) -> bool {
        self.profile.is_some() && self.has_protected_key
    }
    pub fn is_venue_verified(&self) -> bool {
        self.verification.is_some()
            && self.profile.as_ref().is_some_and(|p| {
                self.verification.as_ref().is_some_and(|v| {
                    v.dedicated_wallet_address == p.dedicated_wallet_address
                        && v.derived_signer_address == p.derived_signer_address
                })
            })
    }
    pub fn verification_error(&self) -> Option<&str> {
        self.verification_error.as_deref()
    }

    pub fn verifying(&self) -> bool {
        self.verify_rx.is_some()
    }
    pub fn profile(&self) -> Option<&TreasuryProfile> {
        self.profile.as_ref()
    }
    pub fn verification(&self) -> Option<&HyperliquidVerification> {
        self.verification.as_ref()
    }
    pub fn selected_strategy_config_path(&self) -> Option<std::path::PathBuf> {
        self.loaded_strategy_cfg.as_ref()?;
        let p = self.strategy_config_path.trim();
        (!p.is_empty()).then(|| std::path::PathBuf::from(p))
    }
    pub fn selected_strategy_config_sha3(&self) -> String {
        if let Some((_, ref sha)) = self.loaded_strategy_cfg {
            sha.clone()
        } else {
            static DEFAULT_DIGEST: std::sync::OnceLock<String> = std::sync::OnceLock::new();
            DEFAULT_DIGEST
                .get_or_init(|| {
                    crate::fang_engine::UnifiedStrategyConfig::default()
                        .config_sha3()
                        .unwrap_or_default()
                })
                .clone()
        }
    }
    pub fn is_using_default_strategy_config(&self) -> bool {
        self.loaded_strategy_cfg.is_none()
    }

    pub(crate) fn selected_strategy_config(&self) -> &crate::fang_engine::UnifiedStrategyConfig {
        use crate::fang_engine::UnifiedStrategyConfig;
        static DEFAULT: std::sync::OnceLock<UnifiedStrategyConfig> = std::sync::OnceLock::new();
        match self.loaded_strategy_cfg.as_ref() {
            Some((config, _)) => config,
            None => DEFAULT.get_or_init(UnifiedStrategyConfig::default),
        }
    }

    pub(crate) fn preferred_pilot_strategy(&self, preferred: &str) -> Option<&'static str> {
        let mut ids = self.selected_strategy_config().pilot_strategy_ids();
        let first = ids.next()?;
        if first == preferred {
            return Some(first);
        }
        ids.find(|id| *id == preferred).or(Some(first))
    }

    pub fn invalidate_trusted_cache(&mut self) {
        self.trusted_cache = None;
        self.trusted_rx = None;
        self.trusted_in_flight = false;
    }

    /// Non-blocking TrustStore readiness lookup for the GUI thread: drains completed background
    /// DPAPI/disk verification results and refreshes at most once every 5s off the render thread.
    pub fn cached_trusted_readiness(
        &mut self,
        ctx: &egui::Context,
    ) -> crate::trusted_evidence::TrustedReadiness {
        let mut drained = None;
        let mut disconnected = false;
        if let Some(ref rx) = self.trusted_rx {
            match rx.try_recv() {
                Ok(v) => drained = Some(v),
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => disconnected = true,
            }
        }
        if let Some((sha, readiness)) = drained {
            self.trusted_cache = Some((sha, Instant::now(), readiness));
            self.trusted_in_flight = false;
            self.trusted_rx = None;
        } else if disconnected {
            self.trusted_in_flight = false;
            self.trusted_rx = None;
        }

        let active_cfg_sha = self.selected_strategy_config_sha3();
        let needs_refresh = match &self.trusted_cache {
            Some((sha, at, _)) => sha != &active_cfg_sha || at.elapsed() >= Duration::from_secs(5),
            None => true,
        };
        if needs_refresh && !self.trusted_in_flight {
            let (tx, rx) = mpsc::sync_channel(1);
            self.trusted_rx = Some(rx);
            self.trusted_in_flight = true;
            let sha = active_cfg_sha.clone();
            let ctx = ctx.clone();
            let _ = std::thread::Builder::new()
                .name("hydra-trust-readiness".into())
                .spawn(move || {
                    let now_ms = chrono::Utc::now().timestamp_millis();
                    let binding = crate::trusted_evidence::DeploymentBinding::current(&sha);
                    let readiness = crate::trusted_evidence::TrustStore::open_default()
                        .map(|s| s.readiness(&binding, now_ms))
                        .unwrap_or_else(|_| crate::trusted_evidence::TrustedReadiness {
                            build_identity: binding.build_identity.clone(),
                            strategy_config_sha3: sha.clone(),
                            statuses: Vec::new(),
                            all_satisfied: false,
                        });
                    let _ = tx.send((sha, readiness));
                    ctx.request_repaint();
                });
        }

        if let Some((sha, _, cached)) = &self.trusted_cache {
            if *sha == active_cfg_sha {
                let mut readiness = cached.clone();
                let now_ms = chrono::Utc::now().timestamp_millis();
                for status in &mut readiness.statuses {
                    if status.satisfied
                        && status.expires_at_ms.is_none_or(|expiry| now_ms >= expiry)
                    {
                        status.satisfied = false;
                        status.verified_net_settlement_usdc = None;
                        status.reason =
                            "The last verified record has expired or has no valid deadline.".into();
                        readiness.all_satisfied = false;
                    }
                }
                return readiness;
            }
        }
        let binding = crate::trusted_evidence::DeploymentBinding::current(&active_cfg_sha);
        crate::trusted_evidence::TrustedReadiness {
            build_identity: binding.build_identity,
            strategy_config_sha3: active_cfg_sha,
            statuses: Vec::new(),
            all_satisfied: false,
        }
    }

    pub fn readiness(&self, snapshot: Option<&TelemetrySnapshot>) -> ReadinessReport {
        ReadinessReport::evaluate(
            self.profile.as_ref(),
            self.has_protected_key,
            self.verification.as_ref(),
            snapshot,
        )
    }

    /// Prominent one-click emergency suspension callable from anywhere in the command center.
    pub fn trigger_emergency_suspension(&mut self, reason: &str) {
        self.mode = OperationalMode::Suspended;
        self.wallet_auth_checked = false;
        self.mode_notice = Some(
            "EMERGENCY SUSPENSION ACTIVE — all new trading activity blocked. Protective position management remains available where appropriate.".into(),
        );
        if let Some(store) = &self.store {
            if self.profile.is_some() {
                match store.update_flags(
                    self.risk_ack_checked,
                    false,
                    true,
                    Some(reason.to_owned()),
                ) {
                    Ok(p) => {
                        self.profile = Some(p);
                        self.error_message = None;
                    }
                    Err(e) => {
                        self.error_message = Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                    }
                }
            }
        }
    }

    /// Clear emergency suspension and return safely to DORMANT (never straight to live).
    pub fn clear_emergency_suspension(&mut self) {
        self.mode = OperationalMode::Dormant;
        self.mode_notice =
            Some("Emergency suspension cleared. Mode returned safely to DORMANT.".into());
        if let Some(store) = &self.store {
            if self.profile.is_some() {
                match store.update_flags(self.risk_ack_checked, false, false, None) {
                    Ok(p) => {
                        self.profile = Some(p);
                        self.wallet_auth_checked = false;
                        self.error_message = None;
                    }
                    Err(e) => {
                        self.error_message = Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                    }
                }
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context) -> TreasuryEvents {
        let mut events = TreasuryEvents::default();
        let recv = self.verify_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(res),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                "Hyperliquid verification worker ended unexpectedly.".into(),
            )),
        });
        if let Some(result) = recv {
            self.verify_rx = None;
            match result {
                Ok(snap) => {
                    let v = snap.verification.clone();
                    self.status_message = Some(format!(
                        "[{}] Hyperliquid verified ({} mode · equity ${:.2} · available ${:.2} · {} instruments · {} ms).",
                        snap.network.label(),
                        v.account_mode,
                        v.account_equity_usd,
                        v.withdrawable_collateral_usd,
                        snap.instruments.len(),
                        v.latency_ms
                    ));
                    self.error_message = None;
                    self.verification = Some(v);
                    self.last_discovery = Some(snap);
                    events.offering_illuminated = true;
                }
                Err(err) => {
                    self.verification = None;
                    self.last_discovery = None;
                    self.status_message = None;
                    self.verification_error = Some(err.clone());
                    self.error_message = Some(err);
                }
            }
            ctx.request_repaint();
        }
        let tn_recv = self
            .testnet_probe_rx
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(res) => Some(res),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Testnet probe worker ended unexpectedly.".into()))
                }
            });
        if let Some(res) = tn_recv {
            self.testnet_probe_rx = None;
            match res {
                Ok(summary) => {
                    self.testnet_probe_summary = Some(summary);
                    self.testnet_probe_error = None;
                }
                Err(err) => {
                    self.testnet_probe_error = Some(err);
                }
            }
            ctx.request_repaint();
        }
        let q_recv = self.qualify_rx.as_ref().and_then(|rx| match rx.try_recv() {
            Ok(res) => Some(res),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                "Historical OOS qualification worker ended unexpectedly.".into(),
            )),
        });
        if let Some(res) = q_recv {
            self.qualify_rx = None;
            self.invalidate_trusted_cache();
            match res {
                Ok(summary) => {
                    self.qualify_summary = Some(summary);
                    self.qualify_error = None;
                }
                Err(err) => {
                    self.qualify_error = Some(err);
                }
            }
            ctx.request_repaint();
        }
        let tnq_recv = self
            .testnet_qualify_rx
            .as_ref()
            .and_then(|rx| match rx.try_recv() {
                Ok(res) => Some(res),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(
                    "Testnet functional proof worker ended unexpectedly.".into(),
                )),
            });
        if let Some(res) = tnq_recv {
            self.testnet_qualify_rx = None;
            self.invalidate_trusted_cache();
            match res {
                Ok(summary) => {
                    self.testnet_qualify_summary = Some(summary);
                    self.testnet_qualify_error = None;
                }
                Err(err) => {
                    self.testnet_qualify_error = Some(err);
                }
            }
            ctx.request_repaint();
        }
        events
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        snapshot: Option<&TelemetrySnapshot>,
        time: f32,
        motion: bool,
    ) -> TreasuryEvents {
        let mut events = TreasuryEvents::default();
        let readiness = self.readiness(snapshot);

        // Top Treasury sub-navigation + status strip.
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("LEVIATHAN TREASURY")
                    .monospace()
                    .size(14.0)
                    .strong()
                    .color(AMETHYST),
            );
            let net_col = if self.active_network.is_testnet() {
                CYAN
            } else {
                GOLD
            };
            badge(
                ui,
                &format!("{} VAULT", self.active_network.label()),
                net_col,
            );
            for net in [TradingNetwork::Testnet, TradingNetwork::Mainnet] {
                if ui
                    .selectable_label(
                        self.active_network == net,
                        RichText::new(net.label()).monospace().size(10.0),
                    )
                    .clicked()
                {
                    self.set_network(net);
                }
            }
            ui.label(
                RichText::new("DEDICATED WALLET VAULT  ·  THE OFFERING  ·  OPERATIONAL CONTROL")
                    .monospace()
                    .size(10.0)
                    .color(MUTED),
            );
            ui.separator();
            if ui
                .selectable_label(
                    self.section == TreasurySection::Offering,
                    RichText::new("THE OFFERING").monospace().color(GOLD),
                )
                .clicked()
            {
                self.section = TreasurySection::Offering;
            }
            if ui
                .selectable_label(
                    self.section == TreasurySection::Portfolio,
                    RichText::new("TREASURY & PORTFOLIO")
                        .monospace()
                        .color(EMERALD),
                )
                .clicked()
            {
                self.section = TreasurySection::Portfolio;
            }
            if ui
                .selectable_label(
                    self.section == TreasurySection::Awakening,
                    RichText::new("AWAKENING & AUTONOMY")
                        .monospace()
                        .color(AMETHYST),
                )
                .clicked()
            {
                self.section = TreasurySection::Awakening;
            }
            if ui
                .selectable_label(
                    self.section == TreasurySection::Testnet,
                    RichText::new("TESTNET SANDBOX").monospace().color(CYAN),
                )
                .clicked()
            {
                self.section = TreasurySection::Testnet;
            }
        });
        ui.add_space(6.0);

        match self.section {
            TreasurySection::Offering => {
                self.show_offering(ui, &readiness, time, motion, &mut events);
            }
            TreasurySection::Portfolio => {
                self.show_portfolio(ui, snapshot);
            }
            TreasurySection::Awakening => {
                self.show_awakening(ui, &readiness, &mut events);
            }
            TreasurySection::Testnet => {
                self.show_testnet_sandbox(ui);
            }
        }
        events
    }

    fn show_offering(
        &mut self,
        ui: &mut egui::Ui,
        readiness: &ReadinessReport,
        time: f32,
        motion: bool,
        events: &mut TreasuryEvents,
    ) {
        // 1. Ceremonial obsidian-amethyst Offering Altar visualizer (Treasury -> Heart -> AEGIS & NEXUS).
        let validated = self.is_wallet_configured();
        let verified = self.is_venue_verified();
        offering_altar_banner(ui, validated, verified, self.is_suspended(), time, motion);
        ui.add_space(8.0);

        // 2. Dedicated wallet warning banner (never primary personal wallet).
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 17, 34))
            .stroke(Stroke::new(1.0, GOLD.gamma_multiply(0.55)))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("DEDICATED TRADING WALLET REQUIREMENT")
                        .monospace()
                        .size(11.0)
                        .strong()
                        .color(GOLD),
                );
                ui.label(
                    RichText::new(
                        "Create and fund a dedicated cryptocurrency wallet exclusively for Hydra. Never connect your primary personal wallet. Private signing keys stay strictly on this machine under OS-protected storage and are never transmitted to AI services, telemetry, logs, or developers. Automatic withdrawals and arbitrary transfers are permanently disabled.",
                    )
                    .small()
                    .color(TEXT),
                );
            });
        ui.add_space(8.0);

        if let Some(msg) = &self.status_message {
            ui.colored_label(EMERALD, msg);
        }
        if let Some(err) = &self.error_message {
            ui.colored_label(CRIMSON, format!("TREASURY DIAGNOSTIC · {err}"));
        }

        // 3. Configured Vault Overview OR Onboarding / Replacement Form.
        let show_form = !self.is_wallet_configured() || self.replacing_credentials;
        if let Some(profile) = self.profile.clone() {
            egui::Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(
                    1.0,
                    if verified {
                        EMERALD.gamma_multiply(0.6)
                    } else {
                        AMETHYST.gamma_multiply(0.5)
                    },
                ))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal_wrapped(|ui| {
                        ui.label(
                            RichText::new("VAULTED DEDICATED WALLET")
                                .monospace()
                                .strong()
                                .color(AMETHYST),
                        );
                        badge(
                            ui,
                            if verified {
                                "HYPERLIQUID VERIFIED"
                            } else if self.has_protected_key {
                                "KEY VAULTED (UNVERIFIED ON VENUE)"
                            } else {
                                "PROTECTED KEY MISSING"
                            },
                            if verified {
                                EMERALD
                            } else if self.has_protected_key {
                                GOLD
                            } else {
                                CRIMSON
                            },
                        );
                        badge(
                            ui,
                            if profile.wallet_authorized {
                                "WALLET AUTHORIZED"
                            } else {
                                "AUTHORIZATION OFF"
                            },
                            if profile.wallet_authorized {
                                CYAN
                            } else {
                                MUTED
                            },
                        );
                    });
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("Dedicated wallet:").small().color(MUTED));
                        ui.monospace(&profile.dedicated_wallet_address);
                        ui.label(RichText::new("  |  Derived signer:").small().color(MUTED));
                        ui.monospace(treasury::mask_address(&profile.derived_signer_address));
                    });
                    ui.label(
                        RichText::new(format!(
                            "Relationship: {}  ·  Protection: {}  ·  Private key: •••••••••••••••••••• (OS-protected)",
                            profile.signer_relationship.label(),
                            profile.protection_backend.label()
                        ))
                        .small()
                        .color(MUTED),
                    );
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| {
                        if ui
                            .add_enabled(
                                self.verify_rx.is_none() && self.has_protected_key,
                                egui::Button::new("Verify Hyperliquid Account"),
                            )
                            .on_hover_text(
                                "Read-only public-address query to Hyperliquid /info. Private signing key never touches the network.",
                            )
                            .clicked()
                        {
                            self.start_hyperliquid_verification(&profile, ui.ctx());
                        }
                        if ui.button("Check Local Vault Integrity").clicked() {
                            if let Some(store) = &self.store {
                                match store.verify_vault_integrity() {
                                    Ok(addr) => {
                                        self.integrity_verified = true;
                                        self.status_message = Some(format!(
                                            "Local OS-protected key decrypted and matched signer {}.",
                                            treasury::mask_address(&addr)
                                        ));
                                        self.error_message = None;
                                    }
                                    Err(e) => {
                                        self.integrity_verified = false;
                                        self.error_message =
                                            Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                                    }
                                }
                            }
                        }
                        if ui
                            .button(if self.replacing_credentials {
                                "Cancel Replacement"
                            } else {
                                "Replace Credentials"
                            })
                            .clicked()
                        {
                            self.replacing_credentials = !self.replacing_credentials;
                            scrub_string(&mut self.private_key_input);
                            self.reveal_key = false;
                        }
                        if !self.confirm_removal {
                            if ui.button("Remove Credentials").clicked() {
                                self.confirm_removal = true;
                            }
                        } else {
                            if ui
                                .button(RichText::new("Confirm Permanent Wipe").color(CRIMSON))
                                .clicked()
                            {
                                if let Some(store) = &self.store {
                                    match store.remove_credentials() {
                                        Ok(()) => {
                                            self.profile = None;
                                            self.has_protected_key = false;
                                            self.verification = None;
                                            self.integrity_verified = false;
                                            self.wallet_auth_checked = false;
                                            self.replacing_credentials = false;
                                            self.confirm_removal = false;
                                            scrub_string(&mut self.private_key_input);
                                            self.status_message = Some(
                                                "Dedicated wallet credentials overwritten and removed from Treasury.".into(),
                                            );
                                            self.error_message = None;
                                        }
                                        Err(e) => {
                                            self.error_message = Some(
                                                telemetry::redact_diagnostic(&format!("{e:#}")),
                                            );
                                        }
                                    }
                                }
                            }
                            if ui.button("Cancel").clicked() {
                                self.confirm_removal = false;
                            }
                        }
                    });
                    if self.verify_rx.is_some() {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            ui.label("Verifying dedicated Hyperliquid account (public address only)...");
                        });
                    }

                    // Explicit authorization & acknowledgment controls for existing vaulted wallet.
                    if !show_form {
                        ui.separator();
                        let prev_ack = self.risk_ack_checked;
                        let prev_auth = self.wallet_auth_checked;
                        offering_acknowledgment_box(ui, &mut self.risk_ack_checked);
                        ui.add_enabled_ui(self.risk_ack_checked && !self.is_suspended(), |ui| {
                            ui.checkbox(
                                &mut self.wallet_auth_checked,
                                "Explicitly authorize this dedicated wallet for Hydra (live AWAKENED mode remains gated until all readiness checks pass)",
                            );
                        });
                        if prev_ack != self.risk_ack_checked || prev_auth != self.wallet_auth_checked
                        {
                            if !self.risk_ack_checked {
                                self.wallet_auth_checked = false;
                            }
                            if let Some(store) = &self.store {
                                match store.update_flags(
                                    self.risk_ack_checked,
                                    self.wallet_auth_checked,
                                    self.is_suspended(),
                                    None,
                                ) {
                                    Ok(updated) => {
                                        self.profile = Some(updated);
                                        self.error_message = None;
                                    }
                                    Err(e) => {
                                        self.error_message =
                                            Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                                    }
                                }
                            }
                        }
                    }
                });
            ui.add_space(8.0);
        }

        if show_form {
            egui::Frame::new()
                .fill(SURFACE)
                .stroke(Stroke::new(1.0, AMETHYST.gamma_multiply(0.55)))
                .corner_radius(6)
                .inner_margin(12)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(if self.replacing_credentials {
                            "REPLACE DEDICATED WALLET CREDENTIALS"
                        } else {
                            "THE OFFERING — ENTRUST A DEDICATED WALLET"
                        })
                        .monospace()
                        .size(12.0)
                        .strong()
                        .color(AMETHYST),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Storage protection on this host: {}",
                            ProtectionBackend::current().label()
                        ))
                        .small()
                        .color(MUTED),
                    );
                    ui.add_space(6.0);

                    egui::Grid::new("treasury-offering-grid")
                        .num_columns(2)
                        .spacing([12.0, 8.0])
                        .show(ui, |ui| {
                            ui.label("Dedicated Wallet Public Address");
                            ui.add(
                                egui::TextEdit::singleline(&mut self.wallet_address_input)
                                    .hint_text("0x... (dedicated Hyperliquid trading address)")
                                    .desired_width(440.0),
                            );
                            ui.end_row();

                            ui.label("Private Signing Key (Masked)");
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut self.private_key_input)
                                        .password(!self.reveal_key)
                                        .hint_text("64-hex-char secp256k1 key (stored OS-protected)")
                                        .desired_width(360.0),
                                );
                                ui.checkbox(&mut self.reveal_key, "Show");
                            });
                            ui.end_row();
                        });

                    // Live local format feedback (never prints key material).
                    if !self.wallet_address_input.trim().is_empty()
                        && !self.private_key_input.trim().is_empty()
                    {
                        match treasury::validate_wallet_inputs(
                            &self.wallet_address_input,
                            &self.private_key_input,
                        ) {
                            Ok(v) => {
                                ui.colored_label(
                                    EMERALD,
                                    format!(
                                        "Local identity valid · {} · derived signer {}",
                                        v.signer_relationship.label(),
                                        treasury::mask_address(&v.derived_signer_address)
                                    ),
                                );
                            }
                            Err(e) => {
                                ui.colored_label(GOLD, format!("Validation pending: {e}"));
                            }
                        }
                    }

                    ui.add_space(6.0);
                    offering_acknowledgment_box(ui, &mut self.risk_ack_checked);
                    ui.add_enabled_ui(self.risk_ack_checked, |ui| {
                        ui.checkbox(
                            &mut self.wallet_auth_checked,
                            "Explicitly authorize this dedicated wallet after validation",
                        );
                    });
                    ui.add_space(6.0);

                    if ui
                        .button(
                            RichText::new("Complete The Offering · Save to OS-Protected Vault")
                                .strong()
                                .color(Color32::from_rgb(244, 232, 255)),
                        )
                        .clicked()
                    {
                        if let Some(store) = &self.store {
                            let peer_net = if self.active_network.is_testnet() {
                                TradingNetwork::Mainnet
                            } else {
                                TradingNetwork::Testnet
                            };
                            let peer_store = TreasuryStore::default_store_for(peer_net).ok();
                            match store.save_offering_for_network(
                                self.active_network,
                                peer_store.as_ref(),
                                &self.wallet_address_input,
                                &self.private_key_input,
                                self.risk_ack_checked,
                                self.wallet_auth_checked,
                            ) {
                                Ok(profile) => {
                                    scrub_string(&mut self.private_key_input);
                                    self.reveal_key = false;
                                    self.replacing_credentials = false;
                                    self.verification = None;
                                    self.last_discovery = None;
                                    self.has_protected_key = true;
                                    self.integrity_verified = true;
                                    self.status_message = Some(format!(
                                        "[{}] Dedicated wallet {} sealed in {}. Auto-discovering collateral & instruments...",
                                        self.active_network.label(),
                                        treasury::mask_address(&profile.dedicated_wallet_address),
                                        profile.protection_backend.label()
                                    ));
                                    self.start_hyperliquid_verification(&profile, ui.ctx());
                                    self.profile = Some(profile);
                                    self.error_message = None;
                                    events.offering_illuminated = true;
                                }
                                Err(e) => {
                                    self.error_message =
                                        Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                                }
                            }
                        } else {
                            self.error_message =
                                Some("Treasury OS credential vault is unavailable.".into());
                        }
                    }
                });
            ui.add_space(8.0);
        }

        // 4. Connection Diagnostics & Verification Details.
        if let Some(v) = &self.verification {
            egui::Frame::new()
                .fill(DEEP)
                .stroke(Stroke::new(0.9, EMERALD.gamma_multiply(0.45)))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("HYPERLIQUID VERIFICATION DIAGNOSTICS")
                            .monospace()
                            .size(11.0)
                            .strong()
                            .color(EMERALD),
                    );
                    ui.label(format!(
                        "Verified at {} · latency {} ms · account mode {} · equity ${:.2} · available collateral ${:.2} · margin used ${:.2} · open positions {}",
                        v.verified_at,
                        v.latency_ms,
                        v.account_mode,
                        v.account_equity_usd,
                        v.withdrawable_collateral_usd,
                        v.margin_used_usd,
                        v.open_positions_count
                    ));
                    for d in &v.diagnostics {
                        ui.label(RichText::new(format!("• {d}")).small().color(MUTED));
                    }
                });
            ui.add_space(6.0);
        }

        // 5. Readiness Gate summary directly visible on The Offering tab.
        readiness_gate_panel(ui, readiness);
    }

    fn show_portfolio(&mut self, ui: &mut egui::Ui, snapshot: Option<&TelemetrySnapshot>) {
        let summary = TreasuryPortfolioSummary::build(self.verification.as_ref(), snapshot);
        ui.label(
            RichText::new(
                "Authoritative financial view. Unavailable values remain explicitly unavailable; external deposits and withdrawals are never counted as trading profit.",
            )
            .small()
            .color(MUTED),
        );
        ui.add_space(6.0);

        ui.horizontal_wrapped(|ui| {
            for metric in &summary.metrics {
                let accent = match metric.provenance {
                    MetricProvenance::VerifiedVenue => EMERALD,
                    MetricProvenance::RecordedLocal => CYAN,
                    MetricProvenance::Unavailable => MUTED,
                };
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(0.9, accent.gamma_multiply(0.38)))
                    .corner_radius(6)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_min_width(198.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(metric.label).small().strong().color(TEXT));
                            badge(ui, metric.provenance.badge(), accent);
                        });
                        ui.label(
                            RichText::new(&metric.value)
                                .monospace()
                                .size(16.0)
                                .strong()
                                .color(accent),
                        );
                        ui.label(RichText::new(&metric.note).small().color(MUTED));
                    });
            }
        });
    }

    fn show_awakening(
        &mut self,
        ui: &mut egui::Ui,
        readiness: &ReadinessReport,
        events: &mut TreasuryEvents,
    ) {
        // Emergency Suspension prominent safety deck.
        egui::Frame::new()
            .fill(Color32::from_rgb(28, 12, 16))
            .stroke(Stroke::new(
                1.2,
                if self.is_suspended() {
                    CRIMSON
                } else {
                    CRIMSON.gamma_multiply(0.5)
                },
            ))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("EMERGENCY TRADING SUSPENSION")
                            .monospace()
                            .strong()
                            .color(CRIMSON),
                    );
                    if self.is_suspended() {
                        badge(ui, "SUSPENSION LATCHED", CRIMSON);
                        if ui.button("Clear Suspension -> Return to DORMANT").clicked() {
                            self.clear_emergency_suspension();
                        }
                    } else if ui
                        .button(
                            RichText::new("ACTIVATE EMERGENCY SUSPEND")
                                .strong()
                                .color(CRIMSON),
                        )
                        .clicked()
                    {
                        self.trigger_emergency_suspension("Operator emergency suspension");
                        events.emergency_suspended = true;
                    }
                });
                ui.label(
                    RichText::new(
                        "Blocks all new trading activity immediately. Protective position management remains available where appropriate. The trading engine operates independently and does not require the graphical interface to remain responsive.",
                    )
                    .small()
                    .color(MUTED),
                );
            });
        ui.add_space(8.0);

        // Six operational modes selector.
        ui.label(
            RichText::new("AWAKENING THE BEAST — OPERATIONAL MODE")
                .monospace()
                .size(11.5)
                .strong()
                .color(AMETHYST),
        );
        ui.add_space(4.0);
        ui.vertical(|ui| {
            for mode in OperationalMode::ALL {
                let selected = self.mode == mode;
                let color = mode_color(mode);
                let opens_activation = mode == OperationalMode::Awakened;
                let (label, hint) = if opens_activation {
                    ("ACTIVATION WORKFLOW", "Prepare and review supervised sessions")
                } else {
                    (mode.label(), mode.summary())
                };
                let clicked = treasury_mode_button(ui, label, color, selected).clicked();
                ui.label(RichText::new(hint).small().color(MUTED));
                if clicked {
                    if mode == OperationalMode::Suspended {
                        self.trigger_emergency_suspension("Operator selected SUSPENDED mode");
                        events.emergency_suspended = true;
                    } else if self.is_suspended() {
                        self.mode_notice = Some(
                            "Clear Emergency Suspension explicitly before leaving SUSPENDED mode."
                                .into(),
                        );
                    } else if opens_activation {
                        events.open_activation = true;
                    } else {
                        self.mode = mode;
                        self.mode_notice = Some(format!(
                            "Operational posture set to {} (read-only cockpit; headless engine live authorization remains independently gated).",
                            mode.label()
                        ));
                    }
                }
            }
        });
        if let Some(notice) = &self.mode_notice {
            ui.add_space(4.0);
            ui.colored_label(GOLD, notice);
        }

        ui.add_space(8.0);
        readiness_gate_panel(ui, readiness);
        ui.add_space(8.0);

        // Unified Trusted Evidence & Restricted Mainnet Pilot readiness (cached off the GUI thread).
        let active_cfg_sha = self.selected_strategy_config_sha3();
        let using_default_cfg = self.is_using_default_strategy_config();
        let trusted = self.cached_trusted_readiness(ui.ctx());
        let evidence_ready = trusted.all_satisfied;

        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, CYAN.gamma_multiply(0.45)))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("CERTIFIED STRATEGY ARTIFACT & HISTORICAL OOS QUALIFICATION")
                        .monospace()
                        .size(11.0)
                        .strong()
                        .color(CYAN),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Strategy Config JSON:").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.strategy_config_path)
                            .hint_text("Path to immutable UnifiedStrategyConfig JSON")
                            .desired_width(300.0),
                    );
                    if ui.button("Load Strategy Config").clicked() {
                        let p_str = self.strategy_config_path.trim().to_string();
                        if p_str.is_empty() {
                            self.loaded_strategy_cfg = None;
                            self.strategy_config_error =
                                Some("Enter a strategy config JSON path (or click Use Default Config).".into());
                        } else {
                            match crate::fang_engine::UnifiedStrategyConfig::load_artifact(
                                std::path::Path::new(&p_str),
                            ) {
                                Ok(cfg) => {
                                    let sha = cfg.config_sha3().unwrap_or_default();
                                    self.loaded_strategy_cfg = Some((cfg, sha));
                                    self.strategy_config_error = None;
                                }
                                Err(e) => {
                                    self.loaded_strategy_cfg = None;
                                    self.strategy_config_error = Some(telemetry::redact_diagnostic(&format!("{e:#}")));
                                }
                            }
                        }
                    }
                    if ui.button("Use Default Config").clicked() {
                        self.loaded_strategy_cfg = None;
                        self.strategy_config_error = None;
                    }
                });
                ui.label(
                    RichText::new(if using_default_cfg {
                        format!(
                            "Active Binding: Default UnifiedStrategyConfig · sha3={}…",
                            &active_cfg_sha[..16.min(active_cfg_sha.len())]
                        )
                    } else {
                        format!(
                            "Active Binding: Immutable Artifact ({}) · sha3={}…",
                            self.strategy_config_path.trim(),
                            &active_cfg_sha[..16.min(active_cfg_sha.len())]
                        )
                    })
                    .monospace()
                    .small()
                    .color(MUTED),
                );
                if let Some(ref err) = self.strategy_config_error {
                    ui.colored_label(CRIMSON, err);
                }
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("MultiMarket Dataset JSON:").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.qualify_dataset_path)
                            .hint_text("Path to verified MultiMarketDataset JSON for purged OOS gate")
                            .desired_width(300.0),
                    );
                    let q_busy = self.qualify_rx.is_some();
                    let can_qual = !q_busy && !self.qualify_dataset_path.trim().is_empty();
                    if ui
                        .add_enabled(
                            can_qual,
                            egui::Button::new("Run Historical OOS Qualification -> TrustStore"),
                        )
                        .clicked()
                    {
                        self.start_historical_oos_qualify(ui.ctx());
                    }
                });
                if self.qualify_rx.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Running historical OOS replay + purged walk-forward CV + bootstrap CI...");
                    });
                }
                if let Some(ref ok_msg) = self.qualify_summary {
                    ui.colored_label(EMERALD, ok_msg);
                }
                if let Some(ref err_msg) = self.qualify_error {
                    ui.colored_label(GOLD, err_msg);
                }
            });
        ui.add_space(8.0);
        egui::Frame::new()
            .fill(DEEP)
            .stroke(Stroke::new(
                1.0,
                if evidence_ready {
                    EMERALD.gamma_multiply(0.6)
                } else {
                    GOLD.gamma_multiply(0.5)
                },
            ))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("RESTRICTED MONITORED MAINNET PILOT READINESS (TRUST STORE)")
                            .monospace()
                            .size(11.0)
                            .strong()
                            .color(if evidence_ready { EMERALD } else { GOLD }),
                    );
                    badge(
                        ui,
                        if evidence_ready {
                            "EVIDENCE VERIFIED"
                        } else {
                            "EVIDENCE INCOMPLETE"
                        },
                        if evidence_ready { EMERALD } else { GOLD },
                    );
                });
                ui.label(
                    RichText::new(format!(
                        "Build: {} · Strategy Config Digest: {} · Use the activation workflow to check wallet and worker readiness and approve session limits.",
                        trusted.build_identity,
                        &trusted.strategy_config_sha3[..16.min(trusted.strategy_config_sha3.len())],
                    ))
                    .small()
                    .color(MUTED),
                );
                for st in &trusted.statuses {
                    let col = if st.satisfied { EMERALD } else { CRIMSON };
                    ui.label(
                        RichText::new(format!(
                            "  [{}] {:?}: {}",
                            if st.satisfied { "OK" } else { "BLOCKED" },
                            st.kind,
                            st.reason
                        ))
                        .monospace()
                        .small()
                        .color(col),
                    );
                }
            });
        ui.add_space(8.0);

        // Autonomous Leviathan Architecture Readiness Table.
        ui.label(
            RichText::new("AUTONOMOUS LEVIATHAN ARCHITECTURE MATRIX")
                .monospace()
                .size(11.5)
                .strong()
                .color(CYAN),
        );
        ui.label(
            RichText::new(
                "Engine autonomy is decoupled from GUI responsiveness. Unattended operation remains disabled until all pending settlement, recovery, IPC, and watchdog gates pass.",
            )
            .small()
            .color(MUTED),
        );
        ui.add_space(4.0);
        egui::Grid::new("autonomous-capabilities-grid")
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                ui.strong("Capability");
                ui.strong("Owner");
                ui.strong("Status");
                ui.strong("Current Engineering Reality");
                ui.end_row();
                for cap in AUTONOMOUS_CAPABILITIES {
                    ui.label(cap.name);
                    ui.monospace(cap.head);
                    let col = match cap.stage {
                        CapabilityStage::Implemented => EMERALD,
                        CapabilityStage::Partial => GOLD,
                        CapabilityStage::Pending => MUTED,
                    };
                    ui.label(
                        RichText::new(cap.stage.label())
                            .monospace()
                            .small()
                            .color(col),
                    );
                    ui.label(RichText::new(cap.detail).small().color(MUTED));
                    ui.end_row();
                }
            });
    }

    fn show_testnet_sandbox(&mut self, ui: &mut egui::Ui) {
        egui::Frame::new()
            .fill(Color32::from_rgb(10, 22, 32))
            .stroke(Stroke::new(1.0, CYAN.gamma_multiply(0.65)))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("HYPERLIQUID TESTNET SANDBOX ONLY — ISOLATED TEST IDENTITY")
                        .monospace()
                        .strong()
                        .color(CYAN),
                );
                ui.label(
                    RichText::new(
                        "Structurally isolated from ProductionMainnet (`source = \"b\"`, https://api.hyperliquid-testnet.xyz). Mainnet Treasury keys and production databases are NEVER read or accepted here.",
                    )
                    .small()
                    .color(TEXT),
                );
                ui.add_space(6.0);
                let busy = self.testnet_probe_rx.is_some();
                ui.add_enabled_ui(!busy, |ui| {
                    if ui
                        .button("Probe Testnet Capabilities (Read-Only)")
                        .clicked()
                    {
                        self.start_testnet_probe(ui.ctx());
                    }
                });
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Querying official Hyperliquid Testnet /info metadata & allMids...");
                    });
                }
                if let Some(ref s) = self.testnet_probe_summary {
                    ui.colored_label(EMERALD, s);
                }
                if let Some(ref e) = self.testnet_probe_error {
                    ui.colored_label(CRIMSON, e);
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Bounded Testnet Functional Proof (owner-confirmed disposable wallet + faucet funds only; private key is never persisted or logged):",
                    )
                    .small()
                    .strong()
                    .color(GOLD),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Disposable Testnet Wallet:").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.testnet_wallet_input)
                            .hint_text("0x...")
                            .desired_width(280.0),
                    );
                    ui.label(RichText::new("Symbol:").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.testnet_symbol_input)
                            .desired_width(56.0),
                    );
                    ui.label(RichText::new("Max Notional ($10-$50):").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.testnet_notional_input)
                            .desired_width(56.0),
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Disposable Testnet Private Key:").small().color(MUTED));
                    ui.add(
                        egui::TextEdit::singleline(&mut self.testnet_key_input)
                            .password(!self.testnet_reveal_key)
                            .hint_text("Scrubbed from UI memory immediately on submit")
                            .desired_width(290.0),
                    );
                    ui.checkbox(&mut self.testnet_reveal_key, "Reveal");
                });
                ui.checkbox(
                    &mut self.testnet_confirm_checked,
                    "I confirm this is a disposable Hyperliquid Testnet wallet with faucet funds only (never Mainnet)",
                );
                let tn_busy = self.testnet_qualify_rx.is_some();
                let can_run_tn = !tn_busy
                    && self.testnet_confirm_checked
                    && !self.testnet_wallet_input.trim().is_empty()
                    && !self.testnet_key_input.trim().is_empty();
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            can_run_tn,
                            egui::Button::new("Run Bounded Testnet Functional Proof -> TrustStore"),
                        )
                        .clicked()
                    {
                        self.start_testnet_functional_qualify(ui.ctx());
                    }
                    if ui.button("Clear Testnet Key").clicked() {
                        scrub_string(&mut self.testnet_key_input);
                    }
                });
                if tn_busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Executing bounded Testnet scenario (entry -> native reduce_only stop -> replace -> restart reconciliation -> reduce_only close)...");
                    });
                }
                if let Some(ref s) = self.testnet_qualify_summary {
                    ui.colored_label(EMERALD, s);
                }
                if let Some(ref e) = self.testnet_qualify_error {
                    ui.colored_label(CRIMSON, e);
                }
                ui.add_space(4.0);
                ui.monospace(
                    "CLI equivalent: hydra testnet-qualify --execute-confirmed --wallet 0xYOUR_DISPOSABLE_TESTNET --key-env HYDRA_TESTNET_KEY --out testnet_evidence.json",
                );
            });
    }

    fn start_historical_oos_qualify(&mut self, ctx: &egui::Context) {
        let ds_path = self.qualify_dataset_path.trim().to_string();
        let fang_cfg = self
            .loaded_strategy_cfg
            .as_ref()
            .map(|(c, _)| c.clone())
            .unwrap_or_default();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.qualify_rx = Some(rx);
        self.qualify_summary = None;
        self.qualify_error = None;
        std::thread::Builder::new()
            .name("hydra-oos-qualify".into())
            .spawn(move || {
                let res = (|| -> anyhow::Result<String> {
                    let ds = crate::research::read_json::<crate::oracle_research::MultiMarketDataset>(
                        std::path::Path::new(&ds_path),
                    )?;
                    let tstore = crate::trusted_evidence::TrustStore::open_default()?;
                    let (verdict, payload) = crate::qualification::evaluate_and_record_historical_oos(
                        &ds,
                        &fang_cfg,
                        3,
                        24,
                        Some(&tstore),
                    )?;
                    let net = payload["portfolio"]["metrics"]["net_return_pct"]
                        .as_f64()
                        .unwrap_or(0.0);
                    let trades = payload["portfolio"]["metrics"]["trades_count"]
                        .as_u64()
                        .unwrap_or(0);
                    match verdict {
                        crate::qualification::StrategyAcceptanceVerdict::EligibleForMonitoredPilot {
                            summary,
                        } => Ok(format!(
                            "QUALIFIED in TrustStore (trades={trades}, net={net:+.2}%): {summary}"
                        )),
                        crate::qualification::StrategyAcceptanceVerdict::RejectedKeepDisabled {
                            reasons,
                        } => anyhow::bail!(
                            "NO_QUALIFIED_STRATEGY (recorded failed=false in TrustStore; trades={trades}, net={net:+.2}%): {}",
                            reasons.join("; ")
                        ),
                    }
                })()
                .map_err(|e| telemetry::redact_diagnostic(&format!("{e:#}")));
                let _ = tx.send(res);
                ctx.request_repaint();
            })
            .ok();
    }

    fn start_testnet_functional_qualify(&mut self, ctx: &egui::Context) {
        let notional =
            match crate::testnet_qualify::parse_proof_budget(&self.testnet_notional_input) {
                Ok(notional) => notional,
                Err(error) => {
                    self.testnet_qualify_summary = None;
                    self.testnet_qualify_error = Some(error.to_string());
                    return;
                }
            };
        let wallet = self.testnet_wallet_input.trim().to_string();
        let mut raw_key = std::mem::take(&mut self.testnet_key_input);
        scrub_string(&mut self.testnet_key_input);
        let symbol = self.testnet_symbol_input.trim().to_ascii_uppercase();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.testnet_qualify_rx = Some(rx);
        self.testnet_qualify_summary = None;
        self.testnet_qualify_error = None;
        std::thread::Builder::new()
            .name("hydra-testnet-qualify".into())
            .spawn(move || {
                let res = (|| -> anyhow::Result<String> {
                    anyhow::ensure!(
                        crate::live_gate::is_hyperliquid_testnet_url(
                            crate::hyperliquid_wire::TESTNET_INFO
                        ) && crate::live_gate::is_hyperliquid_testnet_url(
                            crate::hyperliquid_wire::TESTNET_EXCHANGE
                        ),
                        "Testnet URL check failed closed"
                    );
                    let signer = crate::treasury::EngineSignerAuthority::from_disposable_sandbox_key(
                        Some(&wallet),
                        &raw_key,
                    )?;
                    let data_root = crate::paper_store::PaperStore::default_root()
                        .unwrap_or_else(|_| std::env::temp_dir().join("hydra-tn-cfg"));
                    let mut t_cfg = crate::config::AppConfig::load_research(
                        "config/strategies.toml",
                        None,
                    )
                    .or_else(|_| crate::config::AppConfig::from_embedded_defaults(&data_root))?;
                    t_cfg.live_trading = true;
                    t_cfg.hl_account_address = Some(signer.wallet_address().to_string());
                    t_cfg.hl_private_key = Some(raw_key.clone());
                    scrub_string(&mut raw_key);

                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    let report = rt.block_on(async {
                        let adapter = std::sync::Arc::new(
                            crate::adapters::hyperliquid::HyperliquidAdapter::new_testnet(&t_cfg)
                                .await?,
                        );
                        if let Some(ref mut k) = t_cfg.hl_private_key {
                            scrub_string(k);
                        }
                        drop(t_cfg);
                        let work_dir = std::env::temp_dir()
                            .join(format!("hydra-testnet-ui-{}", uuid::Uuid::new_v4()));
                        let tstore = crate::trusted_evidence::TrustStore::open_default()?;
                        let rep = crate::testnet_qualify::run_testnet_scenario(
                            &crate::testnet_qualify::TestnetScenarioParams {
                                account: signer.wallet_address().to_string(),
                                signer: signer.signer_address().to_string(),
                                symbol: symbol.clone(),
                                requested_max_notional_usd: notional,
                                trust_fingerprint: format!(
                                    "hl-testnet-ui-{}-{}",
                                    symbol,
                                    chrono::Utc::now().timestamp()
                                ),
                            },
                            adapter,
                            &work_dir,
                            &tstore,
                            None,
                        )
                        .await;
                        let _ = std::fs::remove_dir_all(&work_dir);
                        rep
                    })?;
                    if report.scenario_passed {
                        Ok(format!(
                            "Testnet PASSED in TrustStore ({}): equity=${:.2}, entry={}, stop_readback={}, replace={}, restart_reconcile={}, close={}, position flat={}, no resting orders={}",
                            report.symbol,
                            report.equity_usd,
                            report.entry_fill_verified,
                            report.stop_readback_verified,
                            report.stop_replace_verified,
                            report.restart_reconciliation_verified,
                            report.close_verified,
                            report.zero_residual_exposure,
                            report.zero_residual_orders,
                        ))
                    } else {
                        anyhow::bail!(
                            "Testnet scenario failed ({}): {:?}",
                            report.symbol,
                            report.failure_reason
                        );
                    }
                })()
                .map_err(|e| telemetry::redact_diagnostic(&format!("{e:#}")));
                let _ = tx.send(res);
                ctx.request_repaint();
            })
            .ok();
    }

    fn start_testnet_probe(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.testnet_probe_rx = Some(rx);
        self.testnet_probe_error = None;
        std::thread::Builder::new()
            .name("hydra-testnet-probe".into())
            .spawn(move || {
                let res = (|| -> anyhow::Result<String> {
                    anyhow::ensure!(
                        crate::live_gate::is_hyperliquid_testnet_url(
                            crate::hyperliquid_wire::TESTNET_INFO
                        ),
                        "Testnet URL verification failed"
                    );
                    let rt = tokio::runtime::Builder::new_current_thread()
                        .enable_all()
                        .build()?;
                    rt.block_on(async {
                        let http = reqwest::Client::builder()
                            .redirect(reqwest::redirect::Policy::none())
                            .timeout(std::time::Duration::from_secs(12))
                            .build()?;
                        let meta: serde_json::Value = http
                            .post(crate::hyperliquid_wire::TESTNET_INFO)
                            .json(&serde_json::json!({ "type": "meta" }))
                            .send()
                            .await?
                            .error_for_status()?
                            .json()
                            .await?;
                        let mids: serde_json::Value = http
                            .post(crate::hyperliquid_wire::TESTNET_INFO)
                            .json(&serde_json::json!({ "type": "allMids" }))
                            .send()
                            .await?
                            .error_for_status()?
                            .json()
                            .await?;
                        let count = meta
                            .get("universe")
                            .and_then(|u| u.as_array())
                            .map_or(0, Vec::len);
                        let btc = mids.get("BTC").and_then(|v| v.as_str()).unwrap_or("n/a");
                        let eth = mids.get("ETH").and_then(|v| v.as_str()).unwrap_or("n/a");
                        Ok(format!(
                            "Hyperliquid Testnet reachable (read-only): {count} perp instruments · BTC mid={btc} · ETH mid={eth}"
                        ))
                    })
                })()
                .map_err(|e| telemetry::redact_diagnostic(&format!("{e:#}")));
                let _ = tx.send(res);
                ctx.request_repaint();
            })
            .ok();
    }

    fn start_hyperliquid_verification(&mut self, profile: &TreasuryProfile, ctx: &egui::Context) {
        let network = self.active_network;
        let wallet = profile.dedicated_wallet_address.clone();
        let signer = profile.derived_signer_address.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::sync_channel(1);
        self.verification_error = None;
        self.error_message = None;
        self.status_message = None;
        match std::thread::Builder::new()
            .name("hydra-treasury-verify".into())
            .spawn(move || {
                let res = treasury::verify_wallet_for_network(network, &wallet, Some(&signer))
                    .map_err(|e| telemetry::redact_diagnostic(&format!("{e:#}")));
                let _ = tx.send(res);
                ctx.request_repaint();
            }) {
            Ok(_) => self.verify_rx = Some(rx),
            Err(error) => {
                let message = format!("Could not start wallet verification: {error}");
                self.verify_rx = None;
                self.verification_error = Some(message.clone());
                self.error_message = Some(message);
            }
        }
    }
}

fn treasury_mode_button(
    ui: &mut egui::Ui,
    label: &str,
    color: Color32,
    selected: bool,
) -> egui::Response {
    let button = egui::Button::new(RichText::new(label).monospace().strong().color(color))
        .selected(selected)
        .fill(if selected {
            Color32::from_rgb(24, 20, 42)
        } else {
            SURFACE
        })
        .stroke(Stroke::new(
            if selected { 1.4 } else { 0.8 },
            color.gamma_multiply(0.65),
        ))
        .wrap();
    let width = ui.available_width().max(1.0);
    ui.add_sized([width, 28.0], button)
}

#[test]
fn treasury_mode_button_can_be_activated_by_keyboard() {
    let ctx = egui::Context::default();
    let mut clicked = false;
    for events in [
        vec![],
        vec![egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        }],
    ] {
        let first_pass = events.is_empty();
        let _ = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    let response = treasury_mode_button(ui, "ACTIVATION WORKFLOW", CYAN, false);
                    if first_pass {
                        response.request_focus();
                    }
                    clicked |= response.clicked();
                });
            },
        );
    }
    assert!(clicked);
}

pub fn mode_color(mode: OperationalMode) -> Color32 {
    match mode {
        OperationalMode::Dormant => Color32::from_rgb(154, 162, 192),
        OperationalMode::Observation => CYAN,
        OperationalMode::Simulation => Color32::from_rgb(208, 194, 248),
        OperationalMode::Awakened => EMERALD,
        OperationalMode::Guardian => GOLD,
        OperationalMode::Suspended => CRIMSON,
    }
}

fn badge(ui: &mut egui::Ui, text: &str, color: Color32) {
    egui::Frame::new()
        .fill(Color32::from_rgb(14, 16, 28))
        .stroke(Stroke::new(0.8, color.gamma_multiply(0.5)))
        .corner_radius(3)
        .inner_margin(egui::Margin::symmetric(5, 2))
        .show(ui, |ui| {
            ui.label(RichText::new(text).monospace().size(9.0).color(color));
        });
}

fn offering_acknowledgment_box(ui: &mut egui::Ui, checked: &mut bool) {
    egui::Frame::new()
        .fill(DEEP)
        .stroke(Stroke::new(1.0, AMETHYST.gamma_multiply(0.55)))
        .corner_radius(5)
        .inner_margin(9)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("\"{OFFERING_ACKNOWLEDGMENT}\""))
                    .italics()
                    .color(Color32::from_rgb(230, 218, 248)),
            );
            ui.add_space(4.0);
            ui.checkbox(
                checked,
                "I acknowledge this risk disclosure and confirm this is a dedicated wallet funded only with capital I am prepared to lose.",
            );
        });
}

fn readiness_gate_panel(ui: &mut egui::Ui, readiness: &ReadinessReport) {
    egui::Frame::new()
        .fill(DEEP)
        .stroke(Stroke::new(0.9, Color32::from_rgb(48, 40, 78)))
        .corner_radius(6)
        .inner_margin(10)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("AUTONOMOUS READINESS GATES")
                        .monospace()
                        .size(11.0)
                        .strong()
                        .color(AMETHYST),
                );
                badge(
                    ui,
                    if readiness.can_awaken {
                        "READY"
                    } else {
                        "AWAKENED LOCKED"
                    },
                    if readiness.can_awaken { EMERALD } else { GOLD },
                );
            });
            ui.add_space(4.0);
            for check in &readiness.checks {
                let col = match check.state {
                    GateState::Passed => EMERALD,
                    GateState::Missing => GOLD,
                    GateState::Blocked => CRIMSON,
                    GateState::PendingCertification => AMETHYST,
                };
                ui.horizontal_wrapped(|ui| {
                    badge(ui, check.state.label(), col);
                    ui.label(RichText::new(check.name).strong().small().color(TEXT));
                    ui.label(
                        RichText::new(format!("— {}", check.detail))
                            .small()
                            .color(MUTED),
                    );
                });
            }
        });
}

/// Ceremonial custom-painted Offering Altar showing Treasury -> Amethyst Heart -> AEGIS & NEXUS.
fn offering_altar_banner(
    ui: &mut egui::Ui,
    validated: bool,
    verified: bool,
    suspended: bool,
    time: f32,
    motion: bool,
) {
    let width = ui.available_width().max(320.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 96.0), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 7.0, Color32::from_rgb(8, 10, 21));
    p.rect_stroke(
        rect,
        7.0,
        Stroke::new(
            1.0,
            if suspended {
                CRIMSON.gamma_multiply(0.65)
            } else if verified {
                EMERALD.gamma_multiply(0.65)
            } else if validated {
                AMETHYST.gamma_multiply(0.75)
            } else {
                Color32::from_rgb(46, 38, 72)
            },
        ),
        egui::StrokeKind::Inside,
    );

    let cy = rect.center().y;
    let left_x = rect.left() + (rect.width() * 0.16).clamp(64.0, 170.0);
    let heart_x = rect.center().x;
    let right_x = rect.right() - (rect.width() * 0.16).clamp(64.0, 170.0);
    let treasury_pt = Pos2::new(left_x, cy);
    let heart_pt = Pos2::new(heart_x, cy);
    let aegis_pt = Pos2::new(right_x, cy - 22.0);
    let nexus_pt = Pos2::new(right_x, cy + 22.0);

    let active_flow = (validated || verified) && !suspended;
    let t = if motion && time.is_finite() {
        time.rem_euclid(3600.0)
    } else {
        0.0
    };
    let pulse = if motion {
        (t * 2.2).sin() * 0.5 + 0.5
    } else {
        0.5
    };

    // Conduit paths: Treasury -> Amethyst Heart -> AEGIS & NEXUS.
    let line_alpha = if active_flow { 185 } else { 52 };
    p.line_segment(
        [treasury_pt, heart_pt],
        Stroke::new(
            if active_flow { 2.2 } else { 1.1 },
            Color32::from_rgba_unmultiplied(184, 122, 255, line_alpha),
        ),
    );
    p.line_segment(
        [heart_pt, aegis_pt],
        Stroke::new(
            if active_flow { 2.0 } else { 1.0 },
            Color32::from_rgba_unmultiplied(58, 232, 165, line_alpha),
        ),
    );
    p.line_segment(
        [heart_pt, nexus_pt],
        Stroke::new(
            if active_flow { 2.0 } else { 1.0 },
            Color32::from_rgba_unmultiplied(73, 151, 255, line_alpha),
        ),
    );

    // Animated light packets ONLY when genuine wallet validation / venue verification succeeded.
    if active_flow && motion {
        let u = (t * 0.55).fract();
        let pkt_in = treasury_pt.lerp(heart_pt, u);
        p.circle_filled(pkt_in, 4.0, Color32::from_rgb(236, 206, 255));
        let u2 = (t * 0.55 + 0.5).fract();
        p.circle_filled(heart_pt.lerp(aegis_pt, u2), 3.4, EMERALD);
        p.circle_filled(heart_pt.lerp(nexus_pt, u2), 3.4, NEXUS_BLUE);
    }

    // Center Amethyst Heart crystal sigil.
    let glow_r = if active_flow {
        30.0 + pulse * 8.0
    } else {
        18.0
    };
    p.circle_filled(
        heart_pt,
        glow_r,
        Color32::from_rgba_unmultiplied(176, 108, 250, if active_flow { 48 } else { 18 }),
    );
    p.add(Shape::convex_polygon(
        vec![
            heart_pt + Vec2::new(0.0, -21.0),
            heart_pt + Vec2::new(16.0, 0.0),
            heart_pt + Vec2::new(0.0, 21.0),
            heart_pt + Vec2::new(-16.0, 0.0),
        ],
        if active_flow {
            Color32::from_rgb(142, 82, 224)
        } else {
            Color32::from_rgb(44, 28, 72)
        },
        Stroke::new(1.3, Color32::from_rgb(220, 192, 255)),
    ));
    p.circle_filled(
        heart_pt,
        if active_flow { 4.2 } else { 2.2 },
        Color32::from_rgb(248, 238, 255),
    );

    // Treasury Vault node (left) & AEGIS/NEXUS nodes (right).
    p.circle_filled(
        treasury_pt,
        10.0,
        if active_flow {
            Color32::from_rgb(64, 42, 92)
        } else {
            Color32::from_rgb(24, 22, 38)
        },
    );
    p.circle_stroke(
        treasury_pt,
        10.0,
        Stroke::new(1.3, if active_flow { GOLD } else { MUTED }),
    );
    p.text(
        treasury_pt + Vec2::new(0.0, 24.0),
        Align2::CENTER_CENTER,
        "TREASURY VAULT",
        FontId::monospace(9.5),
        if active_flow { GOLD } else { MUTED },
    );

    p.circle_filled(aegis_pt, 6.5, Color32::from_rgb(16, 46, 38));
    p.circle_stroke(aegis_pt, 6.5, Stroke::new(1.2, EMERALD));
    p.text(
        aegis_pt + Vec2::new(14.0, 0.0),
        Align2::LEFT_CENTER,
        "AEGIS · RISK",
        FontId::monospace(9.5),
        EMERALD,
    );

    p.circle_filled(nexus_pt, 6.5, Color32::from_rgb(16, 34, 62));
    p.circle_stroke(nexus_pt, 6.5, Stroke::new(1.2, NEXUS_BLUE));
    p.text(
        nexus_pt + Vec2::new(14.0, 0.0),
        Align2::LEFT_CENTER,
        "NEXUS · SIGNER",
        FontId::monospace(9.5),
        NEXUS_BLUE,
    );

    let title = if suspended {
        "EMERGENCY SUSPENSION ACTIVE"
    } else if verified {
        "THE OFFERING · VENUE VERIFIED"
    } else if validated {
        "THE OFFERING · DEDICATED WALLET SEALED"
    } else {
        "THE OFFERING · AWAITING DEDICATED WALLET"
    };
    p.text(
        Pos2::new(heart_x, rect.top() + 14.0),
        Align2::CENTER_CENTER,
        title,
        FontId::monospace(10.0),
        if suspended {
            CRIMSON
        } else if verified {
            EMERALD
        } else if validated {
            Color32::from_rgb(225, 198, 255)
        } else {
            MUTED
        },
    );
}
