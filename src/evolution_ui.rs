//! LEVIATHAN EVOLUTION — native UI tab inside the unified HYDRA cockpit.

use crate::evolution::{
    self, BackupRecord, DownloadProgress, MaintenanceGate, PlatformTarget, ProvenanceStatus,
    SemVer, StagedUpdate, UpdateChannel, UpdateCheckReport, UpdateDiagnostics,
    CANONICAL_RELEASES_PAGE, DEFAULT_GITHUB_RELEASES_API, PINNED_RELEASE_SIGNING_PUBKEY_HEX,
};
use crate::telemetry::TelemetrySnapshot;
use crate::treasury::OperationalMode;
use eframe::egui::{self, Color32, RichText, Stroke, Vec2};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SURFACE: Color32 = Color32::from_rgb(14, 17, 30);
const PANEL: Color32 = Color32::from_rgb(9, 11, 21);
const TEXT: Color32 = Color32::from_rgb(224, 236, 246);
const MUTED: Color32 = Color32::from_rgb(138, 146, 174);
const AMETHYST: Color32 = Color32::from_rgb(179, 116, 250);
const ORCHID: Color32 = Color32::from_rgb(244, 127, 224);
const EMERALD: Color32 = Color32::from_rgb(58, 232, 165);
const CYAN: Color32 = Color32::from_rgb(54, 205, 245);
const AMBER: Color32 = Color32::from_rgb(246, 188, 83);
const CRIMSON: Color32 = Color32::from_rgb(247, 95, 105);

#[derive(Debug, Default, Clone, Copy)]
pub struct EvolutionEvents {
    pub genesis_pulse: bool,
}

enum WorkerReply {
    Checked(Result<UpdateCheckReport, String>),
    Staged(Result<StagedUpdate, String>),
    InstallPrepared(Result<PathBuf, String>),
}

pub struct EvolutionWorkspace {
    installed: SemVer,
    platform: PlatformTarget,
    channel: UpdateChannel,
    updates_root: PathBuf,
    checking: bool,
    downloading: bool,
    preparing_install: Option<bool>,
    prepared_handoff: Option<PathBuf>,
    last_engine_probe: Option<(Instant, bool)>,
    progress: Arc<DownloadProgress>,
    rx: Option<Receiver<WorkerReply>>,
    report: Option<UpdateCheckReport>,
    staged: Option<StagedUpdate>,
    diagnostics: UpdateDiagnostics,
    status_banner: Option<(bool, String)>,
}

impl Default for EvolutionWorkspace {
    fn default() -> Self {
        Self::with_updates_root(evolution::updates_root_dir())
    }
}

impl EvolutionWorkspace {
    fn with_updates_root(updates_root: PathBuf) -> Self {
        let diagnostics = evolution::load_diagnostics(&updates_root);
        let status_banner = evolution::load_last_handoff_error(&updates_root)
            .map(|message| (false, format!("Last update failed. {message}")));
        Self {
            installed: evolution::installed_version(),
            platform: PlatformTarget::current(),
            channel: UpdateChannel::default_for_installed(),
            updates_root,
            checking: false,
            downloading: false,
            preparing_install: None,
            prepared_handoff: None,
            last_engine_probe: None,
            progress: Arc::new(DownloadProgress::default()),
            rx: None,
            report: None,
            staged: None,
            diagnostics,
            status_banner,
        }
    }
    pub fn is_busy(&self) -> bool {
        self.checking || self.downloading || self.preparing_install.is_some()
    }

    pub fn update_available_tag(&self) -> Option<&str> {
        self.report
            .as_ref()
            .filter(|r| r.is_update_available)
            .and_then(|r| r.candidate.as_ref())
            .map(|c| c.tag_name.as_str())
    }

    pub fn trigger_check(&mut self, ctx: &egui::Context) {
        if self.is_busy() {
            return;
        }
        self.checking = true;
        self.status_banner = None;
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let channel = self.channel;
        let installed = self.installed.clone();
        let platform = self.platform;
        let root = self.updates_root.clone();
        let ctx_clone = ctx.clone();
        std::thread::Builder::new()
            .name("hydra-evolution-check".into())
            .spawn(move || {
                let res = evolution::check_for_updates(
                    DEFAULT_GITHUB_RELEASES_API,
                    channel,
                    installed,
                    platform,
                );
                match &res {
                    Ok(rep) => {
                        evolution::record_diagnostic(&root, "check_updates", true, &rep.summary)
                    }
                    Err(err) => evolution::record_diagnostic(
                        &root,
                        "check_updates",
                        false,
                        format!("{err:#}"),
                    ),
                }
                let _ = tx.send(WorkerReply::Checked(res.map_err(|e| format!("{e:#}"))));
                ctx_clone.request_repaint();
            })
            .ok();
    }

    fn trigger_download(&mut self, ctx: &egui::Context) {
        if self.is_busy() {
            return;
        }
        let Some(candidate) = self.report.as_ref().and_then(|r| r.candidate.clone()) else {
            return;
        };
        self.downloading = true;
        self.staged = None;
        self.status_banner = None;
        let progress = Arc::new(DownloadProgress::default());
        self.progress = Arc::clone(&progress);
        let (tx, rx) = mpsc::channel();
        self.rx = Some(rx);
        let root = self.updates_root.clone();
        let ctx_clone = ctx.clone();
        std::thread::Builder::new()
            .name("hydra-evolution-download".into())
            .spawn(move || {
                let res = evolution::download_and_stage_release(
                    &candidate,
                    &root,
                    PINNED_RELEASE_SIGNING_PUBKEY_HEX,
                    progress,
                    false,
                )
                .map_err(|e| format!("{e:#}"));
                let _ = tx.send(WorkerReply::Staged(res));
                ctx_clone.request_repaint();
            })
            .ok();
    }

    fn prepare_install(
        &mut self,
        staged: StagedUpdate,
        gate: MaintenanceGate,
        checksum_only: bool,
        ctx: &egui::Context,
    ) {
        let root = self.updates_root.clone();
        let ctx = ctx.clone();
        let (tx, rx) = mpsc::channel();
        match std::thread::Builder::new()
            .name("hydra-evolution-install".into())
            .spawn(move || {
                let result = (|| {
                    let exe = std::env::current_exe()?;
                    evolution::prepare_verified_restart_script(
                        &staged,
                        &gate,
                        &exe,
                        &root,
                        checksum_only,
                    )
                })()
                .map_err(|error| format!("{error:#}"));
                let _ = tx.send(WorkerReply::InstallPrepared(result));
                ctx.request_repaint();
            }) {
            Ok(_) => {
                self.rx = Some(rx);
                self.preparing_install = Some(true);
                self.status_banner = Some((
                    true,
                    "Verifying the package and backing up the executable.".into(),
                ));
            }
            Err(error) => {
                self.status_banner = Some((
                    false,
                    format!("Could not start update preparation: {error}"),
                ))
            }
        }
    }

    pub fn poll(&mut self, ctx: &egui::Context, workspace_open: bool) -> EvolutionEvents {
        let mut events = EvolutionEvents::default();
        if !workspace_open {
            if let Some(approved) = &mut self.preparing_install {
                *approved = false;
            }
        }
        if !workspace_open && self.prepared_handoff.take().is_some() {
            self.status_banner = Some((
                false,
                "Update prepared, but Evolution was closed. Approve installation again to restart."
                    .into(),
            ));
        }
        if workspace_open && self.downloading {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let mut finished = false;
        if let Some(rx) = &self.rx {
            let reply = match rx.try_recv() {
                Ok(reply) => Some(reply),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(mpsc::TryRecvError::Disconnected) => {
                    finished = true;
                    self.checking = false;
                    self.downloading = false;
                    self.preparing_install = None;
                    self.status_banner = Some((
                        false,
                        "The update worker stopped before reporting a result.".into(),
                    ));
                    None
                }
            };
            if let Some(reply) = reply {
                finished = true;
                events.genesis_pulse = true;
                match reply {
                    WorkerReply::Checked(Ok(report)) => {
                        self.checking = false;
                        self.status_banner = Some((true, report.summary.clone()));
                        self.report = Some(report);
                    }
                    WorkerReply::Checked(Err(err)) => {
                        self.checking = false;
                        self.status_banner = Some((false, format!("Update check failed: {err}")));
                    }
                    WorkerReply::Staged(Ok(staged)) => {
                        self.downloading = false;
                        self.status_banner = Some((
                            true,
                            format!(
                                "Downloaded and SHA-256 verified {} (provenance: {}).",
                                staged.asset_name,
                                staged.provenance.label()
                            ),
                        ));
                        self.staged = Some(staged);
                    }
                    WorkerReply::InstallPrepared(result) => {
                        let approval_current = self.preparing_install.take() == Some(true);
                        match result {
                            Ok(script) if workspace_open && approval_current => self.prepared_handoff = Some(script),
                            Ok(_) => self.status_banner = Some((false, "Update prepared, but Evolution was closed. Approve installation again to restart.".into())),
                            Err(error) => self.status_banner = Some((false, format!("Install preparation refused: {error}"))),
                        }
                    }
                    WorkerReply::Staged(Err(err)) => {
                        self.downloading = false;
                        self.status_banner = Some((
                            false,
                            format!("Package download/verification failed: {err}"),
                        ));
                    }
                }
                self.diagnostics = evolution::load_diagnostics(&self.updates_root);
            }
        }
        if finished {
            self.rx = None;
        }
        events
    }

    fn engine_endpoint_present(
        &mut self,
        now: Instant,
        force: bool,
        check: impl FnOnce() -> bool,
    ) -> bool {
        if let Some((checked_at, present)) = self.last_engine_probe {
            if !force && now.saturating_duration_since(checked_at) < Duration::from_secs(2) {
                return present;
            }
        }
        let present = check();
        self.last_engine_probe = Some((now, present));
        present
    }

    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        mode: OperationalMode,
        snapshot: Option<&TelemetrySnapshot>,
        engine_start_pending: bool,
        check_engine_endpoint: impl FnOnce() -> bool,
    ) -> EvolutionEvents {
        let mut events = EvolutionEvents::default();
        let mut gate = MaintenanceGate::evaluate(mode, snapshot);
        let starting_handoff = self.prepared_handoff.is_some();
        if engine_start_pending
            || self.engine_endpoint_present(Instant::now(), starting_handoff, check_engine_endpoint)
        {
            gate.safe_to_install = false;
            gate.blockers.push("An engine endpoint is still registered. Stop the supervised engine and resolve outstanding execution before updating.".into());
        }

        if let Some(script) = self.prepared_handoff.take() {
            if gate.safe_to_install {
                match evolution::launch_restart_handoff(&script) {
                    Ok(()) => ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(error) => {
                        self.status_banner =
                            Some((false, format!("Update could not start: {error:#}")))
                    }
                }
            } else {
                self.status_banner = Some((false, "Maintenance readiness changed during preparation. Resolve the current blockers before retrying.".into()));
            }
        }

        // Header bar
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new("LEVIATHAN EVOLUTION")
                    .monospace()
                    .strong()
                    .size(14.5)
                    .color(ORCHID),
            );
            ui.label(
                RichText::new("NATIVE UPDATE MANAGER · SHA-256 INTEGRITY · SIGNED PROVENANCE GATE")
                    .monospace()
                    .size(10.0)
                    .color(MUTED),
            );
        });
        ui.add_space(6.0);

        // Summary & channel controls
        egui::Frame::new()
            .fill(SURFACE)
            .stroke(Stroke::new(1.0, ORCHID.gamma_multiply(0.35)))
            .corner_radius(6)
            .inner_margin(10)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new("INSTALLED VERSION")
                            .monospace()
                            .size(9.5)
                            .color(MUTED),
                    );
                    ui.label(
                        RichText::new(format!("v{}", self.installed))
                            .monospace()
                            .strong()
                            .color(CYAN),
                    );
                    ui.separator();
                    ui.label(RichText::new("PLATFORM").monospace().size(9.5).color(MUTED));
                    ui.label(
                        RichText::new(self.platform.display_label())
                            .monospace()
                            .color(TEXT),
                    );
                    ui.separator();
                    ui.label(RichText::new("CHANNEL").monospace().size(9.5).color(MUTED));
                    egui::ComboBox::from_id_salt("evolution-channel")
                        .selected_text(self.channel.label())
                        .show_ui(ui, |ui| {
                            for ch in [UpdateChannel::Development, UpdateChannel::Stable] {
                                ui.selectable_value(&mut self.channel, ch, ch.label());
                            }
                        });
                    ui.separator();
                    let check_btn = ui.add_enabled(
                        !self.is_busy(),
                        egui::Button::new(
                            RichText::new(if self.checking {
                                "Checking GitHub Releases…"
                            } else {
                                "Check for Updates"
                            })
                            .strong()
                            .color(ORCHID),
                        ),
                    );
                    if check_btn.clicked() {
                        self.trigger_check(ui.ctx());
                        events.genesis_pulse = true;
                    }
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!(
                        "{} · Canonical Releases: {}",
                        self.channel.description(),
                        CANONICAL_RELEASES_PAGE
                    ))
                    .small()
                    .color(MUTED),
                );
            });

        ui.add_space(6.0);

        // Safety & Provenance Status Strip
        ui.columns(2, |cols| {
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(
                    1.0,
                    if gate.safe_to_install {
                        EMERALD.gamma_multiply(0.45)
                    } else {
                        CRIMSON.gamma_multiply(0.6)
                    },
                ))
                .corner_radius(6)
                .inner_margin(9)
                .show(&mut cols[0], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("TRADING-SAFE MAINTENANCE GATE")
                            .monospace()
                            .size(10.0)
                            .strong()
                            .color(if gate.safe_to_install { EMERALD } else { CRIMSON }),
                    );
                    if gate.safe_to_install {
                        ui.label(
                            RichText::new(
                                "SAFE — No live/guardian session, no open positions, and no unresolved execution intents.",
                            )
                            .small()
                            .color(TEXT),
                        );
                    } else {
                        for b in &gate.blockers {
                            ui.colored_label(AMBER, format!("• {b}"));
                        }
                    }
                    ui.label(
                        RichText::new(
                            "Local databases, Treasury DPAPI credentials, and risk policies are never touched; restart always boots DORMANT.",
                        )
                        .small()
                        .color(MUTED),
                    );
                });

            let signing_configured = PINNED_RELEASE_SIGNING_PUBKEY_HEX.is_some();
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(
                    1.0,
                    if signing_configured {
                        EMERALD.gamma_multiply(0.45)
                    } else {
                        AMBER.gamma_multiply(0.55)
                    },
                ))
                .corner_radius(6)
                .inner_margin(9)
                .show(&mut cols[1], |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("SIGNED PROVENANCE POLICY")
                            .monospace()
                            .size(10.0)
                            .strong()
                            .color(if signing_configured { EMERALD } else { AMBER }),
                    );
                    if signing_configured {
                        ui.label(
                            RichText::new("Pinned secp256k1 release-signing key active.")
                                .small()
                                .color(EMERALD),
                        );
                    } else {
                        ui.label(
                            RichText::new(
                                "Automatic installation is LOCKED until pinned release-signing key infrastructure is configured. SHA-256 verification and manual staging remain available.",
                            )
                            .small()
                            .color(AMBER),
                        );
                    }
                });
        });

        if let Some((ok, msg)) = &self.status_banner {
            ui.add_space(6.0);
            ui.colored_label(if *ok { EMERALD } else { AMBER }, msg);
        }

        // Download progress bar
        if self.downloading {
            ui.add_space(6.0);
            let frac = self.progress.fraction();
            let done = self
                .progress
                .downloaded_bytes
                .load(std::sync::atomic::Ordering::Relaxed);
            let total = self
                .progress
                .total_bytes
                .load(std::sync::atomic::Ordering::Relaxed);
            ui.horizontal(|ui| {
                ui.add(
                    egui::ProgressBar::new(frac)
                        .desired_width(360.0)
                        .text(format!(
                            "{:.1} / {:.1} MiB ({:.0}%)",
                            done as f64 / 1_048_576.0,
                            total as f64 / 1_048_576.0,
                            frac * 100.0
                        )),
                );
                if ui.button("Cancel Download").clicked() {
                    self.progress.cancel();
                }
            });
        }

        // Release Candidate Panel
        if let Some(report) = self.report.clone() {
            ui.add_space(8.0);
            if let Some(cand) = &report.candidate {
                egui::Frame::new()
                    .fill(SURFACE)
                    .stroke(Stroke::new(1.0, AMETHYST.gamma_multiply(0.4)))
                    .corner_radius(6)
                    .inner_margin(10)
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(&cand.title)
                                    .strong()
                                    .size(13.5)
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(format!(
                                    "[{} · {}]",
                                    cand.tag_name,
                                    if cand.prerelease { "PRERELEASE" } else { "STABLE" }
                                ))
                                .monospace()
                                .size(10.0)
                                .color(if cand.prerelease { AMBER } else { EMERALD }),
                            );
                        });
                        ui.label(
                            RichText::new(format!(
                                "Published: {} · URL: {}",
                                cand.published_at, cand.html_url
                            ))
                            .small()
                            .color(MUTED),
                        );
                        ui.add_space(4.0);
                        match (&cand.primary_asset, &cand.checksum_asset) {
                            (Some(asset), Some(sums)) => {
                                ui.label(
                                    RichText::new(format!(
                                        "Matched Package: {} ({:.2} MiB) · Checksums: {}",
                                        asset.name,
                                        asset.size as f64 / 1_048_576.0,
                                        sums.name
                                    ))
                                    .monospace()
                                    .small()
                                    .color(CYAN),
                                );
                                ui.add_space(4.0);
                                ui.horizontal_wrapped(|ui| {
                                    let dl_btn = ui.add_enabled(
                                        !self.is_busy(),
                                        egui::Button::new(
                                            RichText::new("Download & Verify Package (SHA-256)")
                                                .strong()
                                                .color(EMERALD),
                                        ),
                                    );
                                    if dl_btn.clicked() {
                                        self.trigger_download(ui.ctx());
                                        events.genesis_pulse = true;
                                    }
                                });
                            }
                            (None, _) => {
                                ui.colored_label(
                                    AMBER,
                                    format!(
                                        "No compatible binary asset found for {}.",
                                        self.platform.display_label()
                                    ),
                                );
                            }
                            (Some(_), None) => {
                                ui.colored_label(
                                    AMBER,
                                    "Release is missing SHA256SUMS.txt — unverified downloads are refused.",
                                );
                            }
                        }
                        ui.add_space(6.0);
                        ui.collapsing("Release Notes", |ui| {
                            egui::ScrollArea::vertical()
                                .id_salt("evolution-notes-scroll")
                                .max_height(150.0)
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(&cand.release_notes)
                                            .monospace()
                                            .size(11.0)
                                            .color(TEXT),
                                    );
                                });
                        });
                    });
            }
        }

        // Staged Package & Rollback Controls
        if let Some(staged) = self.staged.clone() {
            ui.add_space(8.0);
            egui::Frame::new()
                .fill(PANEL)
                .stroke(Stroke::new(1.0, CYAN.gamma_multiply(0.45)))
                .corner_radius(6)
                .inner_margin(10)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("STAGED PACKAGE VERIFICATION")
                            .monospace()
                            .strong()
                            .color(CYAN),
                    );
                    ui.label(
                        RichText::new(format!("Staged file: {}", staged.staged_path.display()))
                            .monospace()
                            .small(),
                    );
                    ui.label(
                        RichText::new(format!(
                            "SHA-256: {} ({})",
                            staged.sha256,
                            if staged.sha256_verified { "MATCHED" } else { "FAILED" }
                        ))
                        .monospace()
                        .small()
                        .color(if staged.sha256_verified { EMERALD } else { CRIMSON }),
                    );
                    ui.label(
                        RichText::new(format!("Provenance: {}", staged.provenance.label()))
                            .monospace()
                            .small()
                            .color(match staged.provenance {
                                ProvenanceStatus::Verified { .. } => EMERALD,
                                ProvenanceStatus::Invalid(_) => CRIMSON,
                                _ => AMBER,
                            }),
                    );
                    ui.add_space(4.0);
                    let checksum_only = staged.checksum_install_allowed();
                    let can_apply = cfg!(windows) && !self.is_busy() && gate.safe_to_install && (staged.auto_install_allowed() || checksum_only);
                    if checksum_only {
                        ui.colored_label(AMBER, "Official GitHub package with matching SHA-256. Release signature is unavailable.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        let apply_btn = ui.add_enabled(
                            can_apply,
                            egui::Button::new(
                                RichText::new(if checksum_only { "Approve checksum-only update and restart" } else { "Apply signed update and restart" }).strong(),
                            ),
                        );
                        if apply_btn.clicked() {
                            self.prepare_install(staged.clone(), gate.clone(), checksum_only, ui.ctx());
                        }
                        if !staged.auto_install_allowed() && !checksum_only {
                            ui.label(
                                RichText::new(
                                    "This package is ineligible for installation. Refresh releases and stage a complete official package.",
                                )
                                .small()
                                .color(MUTED),
                            );
                        }
                    });
                });
        }

        // Backup & Diagnostics section
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(
                    !self.is_busy(),
                    egui::Button::new("Create Backup of Current Executable"),
                )
                .clicked()
            {
                if let Ok(exe) = std::env::current_exe() {
                    match evolution::backup_executable(
                        &exe,
                        &self.installed.to_string(),
                        &self.updates_root,
                    ) {
                        Ok(rec) => {
                            self.status_banner = Some((
                                true,
                                format!("Verified backup saved to {}", rec.backup_path.display()),
                            ));
                        }
                        Err(err) => {
                            self.status_banner = Some((false, format!("Backup failed: {err:#}")));
                        }
                    }
                    self.diagnostics = evolution::load_diagnostics(&self.updates_root);
                }
            }
            ui.label(
                RichText::new(format!(
                    "Staging & backup root: {}",
                    self.updates_root.display()
                ))
                .monospace()
                .small()
                .color(MUTED),
            );
        });

        if !self.diagnostics.backups.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(
                format!("Rollback Backups ({})", self.diagnostics.backups.len()),
                |ui| {
                    let backups: Vec<BackupRecord> =
                        self.diagnostics.backups.iter().rev().cloned().collect();
                    for b in backups {
                        ui.label(
                            RichText::new(format!(
                                "{} · v{} · sha256={}… · {}",
                                b.created_at,
                                b.installed_version,
                                &b.sha256[..16.min(b.sha256.len())],
                                b.backup_path.display()
                            ))
                            .monospace()
                            .size(10.5)
                            .color(MUTED),
                        );
                    }
                },
            );
        }

        if !self.diagnostics.entries.is_empty() {
            ui.add_space(4.0);
            ui.collapsing(
                format!(
                    "Installation Diagnostics ({})",
                    self.diagnostics.entries.len()
                ),
                |ui| {
                    for entry in self.diagnostics.entries.iter().rev().take(12) {
                        ui.horizontal_wrapped(|ui| {
                            let (dot, _) =
                                ui.allocate_exact_size(Vec2::new(6.0, 6.0), egui::Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                2.8,
                                if entry.ok { EMERALD } else { AMBER },
                            );
                            ui.label(
                                RichText::new(format!(
                                    "{} [{}] {}",
                                    entry.timestamp, entry.stage, entry.message
                                ))
                                .monospace()
                                .size(10.0)
                                .color(if entry.ok {
                                    TEXT
                                } else {
                                    AMBER
                                }),
                            );
                        });
                    }
                },
            );
        }

        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_endpoint_probe_is_throttled_but_handoff_forces_a_fresh_result() {
        let root = tempfile::tempdir().unwrap();
        let mut workspace = EvolutionWorkspace::with_updates_root(root.path().into());
        let now = Instant::now();
        assert!(!workspace.engine_endpoint_present(now, false, || false));
        assert!(!workspace.engine_endpoint_present(now, false, || panic!("cached result expected")));
        assert!(workspace.engine_endpoint_present(now, true, || true));
        assert!(!workspace.engine_endpoint_present(now + Duration::from_secs(2), false, || false));
    }

    #[test]
    fn leaving_evolution_invalidates_pending_install_even_after_returning() {
        let root = tempfile::tempdir().unwrap();
        let mut workspace = EvolutionWorkspace::with_updates_root(root.path().into());
        let context = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        workspace.rx = Some(rx);
        workspace.preparing_install = Some(true);

        workspace.poll(&context, false);
        assert!(workspace.is_busy());
        tx.send(WorkerReply::InstallPrepared(Ok(root
            .path()
            .join("handoff.ps1"))))
            .unwrap();
        workspace.poll(&context, true);

        assert!(!workspace.is_busy());
        assert!(workspace.prepared_handoff.is_none());
        assert!(workspace.status_banner.as_ref().is_some_and(|(ok, _)| !ok));
    }

    #[test]
    fn disconnected_update_worker_releases_busy_state() {
        let root = tempfile::tempdir().unwrap();
        let mut workspace = EvolutionWorkspace::with_updates_root(root.path().into());
        let context = egui::Context::default();
        let (tx, rx) = mpsc::channel();
        workspace.rx = Some(rx);
        workspace.preparing_install = Some(true);
        drop(tx);

        workspace.poll(&context, true);

        assert!(!workspace.is_busy());
        assert!(workspace.rx.is_none());
        assert!(workspace.prepared_handoff.is_none());
    }
}
