<div align="center">

<img src="docs/assets/leviathan-banner.svg" width="100%" alt="HYDRA — Project Leviathan. Seven heads. One heart. One treasury. Continuous evolution." />

# Quantitative intelligence, engineered around evidence.

**A native Rust trading engine, living seven-headed WGPU command sanctuary, and research platform for Hyperliquid.**<br>
Obsidian-glass command center · Dedicated OS-protected Treasury · Verified native updates · Explicit uncertainty.

[![Release](docs/assets/release-badge.svg)](https://github.com/ShamelesAbyss/Hydra/releases) [![Main workflow status](https://github.com/ShamelesAbyss/Hydra/actions/workflows/verify.yml/badge.svg?branch=main)](https://github.com/ShamelesAbyss/Hydra/actions/workflows/verify.yml?query=branch%3Amain) [![Offline tests on main](docs/assets/offline-tests-badge.svg)](TEST_RESULTS.md) [![Language](docs/assets/rust-badge.svg)](Cargo.toml) [![License](docs/assets/license-badge.svg)](LICENSE)

[![Windows native](docs/assets/windows-badge.svg)](#distribution) [![Linux headless](docs/assets/linux-badge.svg)](#distribution) [![Dependency audit](docs/assets/audit-badge.svg)](DEPENDENCY_AUDIT.md)

[**Distribution**](#distribution) · [**Sanctuary**](#cockpit) · [**Treasury**](#treasury) · [**Evolution**](#evolution) · [**Seven Heads**](#seven-heads) · [**Architecture**](#architecture) · [**Quick Start**](#quick-start) · [**Readiness**](#readiness) · [**Atlas**](#atlas)

</div>

> [!IMPORTANT]
> **Public Release `v2.2.0 | PROJECT SOVEREIGN AUTONOMY (AUTONOMOUS TESTNET & RESTRICTED MAINNET PILOT)`. Mainnet fails closed in `MODE: DORMANT` pending external strategy acceptance, owner Testnet functional proof, and owner pilot consent; Testnet supports autonomous sandbox operation (`PilotGrantScope::TestnetSandbox`) independently of Mainnet profitability certification.**
> Public distribution does **not** certify unattended live trading or profitable Mainnet edge. **Project Sovereign Autonomy (`v2.2.0`, advancing from `v2.1.0`)** delivers the wallet-driven standalone graphical workflow in `hydra-cockpit`: explicit `TESTNET` / `MAINNET` network selection with strictly isolated OS-protected wallets, endpoints, databases, and signing domains; live venue discovery of collateral and exchange instrument constraints; automatic equity-scaled financial boundary proposals; unified **Sovereign Autonomous Control Center** (**Start Leviathan**, **Pause New Entries**, **Resume Authorized Operation**, **Emergency Suspend**, **Stop Nonessential Background Tasks**, **Graceful Shutdown**, **Decision & Rejection Explanation Feed**, **Active Tasks & Resource Monitor** with automatic FPS/research throttling); `FundingAwareCarry` + in-app autonomous research/Testnet qualification (`src/autonomy.rs`); and COGNITION auto-disablement on deteriorating strategies. **Why Mainnet stays locked (`NO_QUALIFIED_STRATEGY`):** (1) prior historical strategy campaigns returned `NO_QUALIFIED_STRATEGY` (`v2.0.1` Lab `BTC/ETH/SOL` 1h `-9.27%` holdout / `-0.83%` WF OOS; `v2.1.0` Lab v3 Track A `-14.65%` holdout / `-1.71%` WF OOS, Track B `-1.60%` WF OOS), (2) real owner-funded Hyperliquid Testnet functional execution requires owner sandbox credentials/funds, (3) no owner `MonitoredPilotGrant` is shipped, (4) unattended `AWAKENED` operation stays `PendingCertification`, and (5) `PINNED_RELEASE_SIGNING_PUBKEY_HEX` remains unset. All historical releases remain preserved in [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases).
>
> **Financial Risk Disclosure:** Cryptocurrency perpetual futures involve substantial risk of total capital loss. Entrust Leviathan only with a separate dedicated wallet funded solely with capital you are fully prepared to lose. No strategy, adaptive model, or backtest guarantees profit.

---

## Project Leviathan

[Contributing & Branch Policy](CONTRIBUTING.md) · [Engineering Handoff](PROJECT_STATUS.md) · [Milestone Matrix](MILESTONE_MATRIX.md) · [Release Notes](RELEASE_NOTES.md)

Hydra unifies market discovery, strategy planning, shadow learning, persistent risk authority, durable execution evidence, historical validation, evolutionary optimization, dedicated wallet vaulting, and native update verification inside **one single-window Rust application**.

Its identity is a living seven-headed cybernetic dragon anchored by a central **Amethyst Heart**: each head represents a distinct quantitative discipline, while one local engine owns durable SQLite evidence. Intents are journaled before submission. Ambiguous acknowledgments stay ambiguous. Missing fees and funding remain explicitly unknown rather than becoming invented profit.

<a id="distribution"></a>
## Releases & Distribution

Compiled executables, portable packages, source archives, release notes and SHA-256 checksums are available through the repository's [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases) section.

| Track | Current Status | Contents in GitHub Releases |
| :--- | :--- | :--- |
| **Latest Public Release** | **`v2.2.0 \| PROJECT SOVEREIGN AUTONOMY (AUTONOMOUS TESTNET & RESTRICTED MAINNET PILOT)`** | Self-contained **`HYDRA-Leviathan-Windows-x64.exe`** (`WGPU 3D PBR` Spatial Sanctuary + `--watchdog-supervisor` / `--engine-worker --pilot-capable --network <testnet\|mainnet>`, dual-network Treasury isolation & wallet auto-discovery, equity-scaled boundary proposals, autonomous Testnet sandbox execution, in-app research/Testnet qualification, Sovereign Control Center, COGNITION auto-disablement, `FundingAwareCarry`, `tests/sovereign_autonomy_e2e.rs`, Glow compatibility), Windows portable ZIP, Linux x86_64 headless `tar.gz`, exact-tag source ZIP, `release-manifest.json`, and SHA-256 checksum manifests |
| **Qualification & Activation Gate** | **Testnet Autonomous / Mainnet Locked (`MODE: DORMANT`)** | Mainnet boots dormant with **`NO_QUALIFIED_STRATEGY`** pending external OOS strategy acceptance, owner Testnet proof & pilot consent; Testnet exercises full trading/AEGIS/settlement machinery independently using valueless funds |
| **Authoritative Development Branch** | [`main`](https://github.com/ShamelesAbyss/Hydra/tree/main) | Continuous engineering directly on `main` (internal test prereleases never replace Latest) |

- **Windows x64 (Standard Users):** Obtain **`HYDRA-Leviathan-Windows-x64.exe`** from the repository's [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases) page, verify its SHA-256 hash against the accompanying `SHA256SUMS.txt` manifest, and double-click to launch. No Rust, Python, PowerShell, CLI arguments, repository clone, or ZIP extraction is required. On a clean Windows profile, Hydra initializes `%LOCALAPPDATA%\Hydra\data\hydra.db` automatically and boots safely into `MODE: DORMANT` with trading disabled.
- **Windows Portable & Linux Headless (Advanced Users):** Portable Windows archives (including the headless/Ratatui `hydra.exe` engine) and verified Ubuntu x86_64 headless `tar.gz` packages are published alongside the standalone executable in [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases).
- **Executable Signing Notice:** Current engineering prereleases are **unsigned** Windows executables. macOS and Linux native graphical packages are not currently verified. The [retired 1.6.2 archive](https://github.com/ShamelesAbyss/Hydra/tree/archive/dead-code-hydra-1.6.2) is preserved strictly for historical reference and must never be used for live trading.

---

<a id="cockpit"></a>
## The Living Leviathan Command Sanctuary

<img src="docs/assets/leviathan-awakened-wgpu.png" width="100%" alt="Actual native WGPU 3D PBR Spatial Sanctuary capture showing the full-bleed 96-bone articulated 3D seven-headed Leviathan, fixed top safety bar, holographic dock, Amethyst Heart, and Ashlan Haley Rapponotti memorial" />

*Actual native `--release --features desktop-wgpu` **SPATIAL** Sovereign Overview capture (`v1.9.0`, RTX 4070, `WGPU 3D PBR`) against a clean dormant offline database.*

<img src="docs/assets/leviathan-spatial-workspaces.png" width="100%" alt="Actual native WGPU 3D PBR Spatial Workspace capture showing a translucent obsidian-glass FANG holographic interface floating beside its articulated dragon head with a live glowing energy conduit" />

*Interactive Hybrid World-Space + Native `egui` floating workspace (`--mode spatial --head 1`): obsidian-glass panels anchor smoothly in 3D space, accept 3D drag repositioning, remain upright and unmirrored at every orbit angle, and invite each head's gaze and whole-body posture to acknowledge open panels.*

<img src="docs/assets/leviathan-orbit-profile.png" width="100%" alt="Actual native WGPU 3D PBR 360-degree orbital capture at 52 degrees azimuth focusing on AEGIS with a camera-facing floating Risk Shield workspace" />

*360° Sanctuary Orbit (`--orbit 52 --head 3`): camera-basis billboarding keeps the `AEGIS · RISK SHIELD` panel upright and readable from oblique angles while preserving clean clearance for Ashlan's memorial and fixed top safety controls.*

<img src="docs/assets/leviathan-focused-head.png" width="100%" alt="Actual native WGPU 3D PBR Classic mode 3/4 focused close-up of FANG showing docked side intelligence and protection rails alongside the inline workspace drawer" />

*Interchangeable **`CLASSIC`** presentation mode (`--mode classic --head 1`) retaining docked Intelligence and Protection rails plus resizable inline drawers alongside the 3D Leviathan.*

| Surface | Available Today |
| :--- | :--- |
| **Unified WGPU 3D PBR Spatial Sanctuary** | 96-bone articulated 3D seven-headed Leviathan with dorsal thoracic armor, `1536 × 1536` PCF shadow mapping, Cook-Torrance GGX PBR, HDR bloom, ACES compositing, `Low`/`Medium`/`High`/`Ultra`/`Cinematic` presets, `TIMESTAMP_QUERY` GPU pass timing, 360° camera orbit + collision avoidance, 7 personality-paced aware heads + whole-body compensation, Hybrid World-Space + Native `egui` holographic workspaces, interchangeable `SPATIAL \| CLASSIC` modes, Glow fallback, and permanent Ashlan memorial |
| **Leviathan Treasury & The Offering** | Dedicated-wallet onboarding altar (`Alt+T` / `--treasury`), Windows DPAPI encryption (`CryptProtectData`) on Windows and strict `0700`/`0600` owner-only filesystem permissions on Unix, read-only public-address Hyperliquid verification, truthful 12-metric portfolio surface, 6 operational modes (`DORMANT`..`SUSPENDED`), and permanent fixed `EMERGENCY SUSPEND` |
| **Leviathan Evolution (Updates)** | Integrated native update manager (`Alt+U` / `--updates` / `CHECK FOR UPDATES`), GitHub Releases channel filtering (`Stable` / `Development`), SemVer comparison, FIPS 180-4 SHA-256 verification, `secp256k1` signed-manifest provenance checks, staging/backup/rollback, and trading-safe maintenance gating |
| **Research Workspaces & CLI** | HUNTER Radar, liquidity map & causal microstructure (`hunter_microstructure`), FANG 7-strategy unified planner & bounded grids (`fang-registry`), COGNITION Bayesian/calibration/drift stats (`cognition-stats`), AEGIS stress matrix, ORACLE multi-market purged walk-forward (`oracle-portfolio`), and GENESIS constraint-aware NSGA-II (`genesis-nsga2`) |
| **Terminal (Ratatui) & Headless CLI** | Independent engine runtime, bounded Ratatui TUI, configuration checks, ledger sync, and offline forensic inspectors (`status-history`, `wire-history`, `intent-evidence`) |

<details>
<summary>View historical alpha.9 baseline cockpit capture (comparison)</summary>

<br>

![Actual Hydra alpha.9 native cockpit connected to an empty local history](docs/assets/cockpit-local-history.png)

*Preserved alpha.9 baseline capture demonstrating the architectural evolution into the unified WGPU Leviathan sanctuary.*

</details>

---

<a id="treasury"></a>
## Leviathan Treasury & The Offering

<img src="docs/assets/leviathan-treasury-offering.png" width="100%" alt="Actual native WGPU capture of LEVIATHAN TREASURY and THE OFFERING dedicated-wallet onboarding altar inside the unified Hydra command center" />

*Actual native capture of **LEVIATHAN TREASURY** and **THE OFFERING** inside the unified command window (`--treasury`).*

- **Dedicated Trading Wallet Only:** Operators must create and fund a **separate dedicated cryptocurrency wallet** solely for Hydra and never connect their primary personal wallet. Seed phrases are never requested.
- **OS-Protected Local Vault:** Private signing keys are encrypted locally on Windows via Windows DPAPI (`CryptProtectData`, current OS user scope) or stored under strict `chmod 0700`/`0600` owner-only filesystem permissions (not encryption) on Unix, held in zeroizing memory buffers (`SecretString`), masked in native inputs, and never transmitted to AI services, logs, telemetry, or developers.
- **Genuine Validation & No Withdrawals:** Verification queries Hyperliquid `/info` using **only the public address** (validating signer/agent role, standard perp `disabled` abstraction mode, collateral, and margin). Automatic withdrawals and arbitrary transfers are permanently absent.
- **Operational Modes & Emergency Suspend:** Supports `DORMANT`, `OBSERVATION`, `SIMULATION`, gated `AWAKENED` (locked until full live certification passes), `GUARDIAN`, and persistent `SUSPENDED` via a prominent one-click **`EMERGENCY SUSPEND`** control.

---

<a id="evolution"></a>
## Leviathan Evolution — Native Update Manager

<img src="docs/assets/leviathan-evolution-updates.png" width="100%" alt="Actual native WGPU capture of LEVIATHAN EVOLUTION native update manager showing installed version, channel selector, trading-safe maintenance gate, signed provenance policy, and backup/diagnostic controls" />

*Actual native capture of **LEVIATHAN EVOLUTION** (`--updates` / `Alt+U` / top-bar **`CHECK FOR UPDATES`** button).*

- **Truthful Channel & SemVer Resolution:** Queries the official GitHub Releases API (`Development` and `Stable` channels), skips drafts, selects the exact platform/architecture artifact, and never misuses `/releases/latest` to retrieve prereleases.
- **Integrity & Cryptographic Provenance:** Streams downloads with live progress and cancellation, verifies FIPS 180-4 SHA-256 digests against the release's `SHA256SUMS.txt` manifest, and enforces `secp256k1` ECDSA signed-manifest verification. **Automatic installation stays strictly locked** until pinned release-signing key infrastructure is configured.
- **Trading-Safe Maintenance Gate & Rollback:** Refuses to apply updates or restart whenever `AWAKENED`/`GUARDIAN` mode is active, open positions exist, or execution intents remain unresolved. Creates SHA-256-verified backups before replacement, preserves `%LOCALAPPDATA%\Hydra\data\` and Treasury credentials untouched, and never auto-resumes live trading after restart.

---

<a id="seven-heads"></a>
## Seven Heads. Distinct Responsibilities.

[01 Hunter](#hunter) · [02 Fang](#fang) · [03 Cognition](#cognition) · [04 Aegis](#aegis) · [05 Nexus](#nexus) · [06 Oracle](#oracle) · [07 Genesis](#genesis)

These seven heads represent logical subsystem boundaries inside one native Rust application. A visible head reflects its structured role and real local evidence — never a claim that every planned live capability is certified.

<a id="hunter"></a>
<img src="docs/assets/head-hunter.svg" width="100%" alt="01 HUNTER — Market perception" />

**Observe the field.** Evaluates configured markets, candle inputs, spread/liquidity filters, and watchlist hysteresis through CLI and the native Radar workspace. [HUNTER guide](HUNTER.md).

<img src="docs/assets/hunter-workspace.png" width="100%" alt="Actual native HUNTER Radar workspace before loading a market snapshot" />

*Implemented: read-only public Hyperliquid perpetual market acquisition (`metaAndAssetCtxs`) with portfolio-aware diversification ranking, plus offline approved-market eligibility, liquidity/cost/directionality ranking, and watchlist hysteresis inside the native Radar. Next: WebSocket streaming resilience and guarded planner-connected rotation.*

<a id="fang"></a>
<img src="docs/assets/head-fang.svg" width="100%" alt="02 FANG — Strategy and intent" />

**Turn context into bounded intent.** Preserves divergence, momentum/breakout, and mean-reversion strategies alongside offline deterministic arbitration, ownership checks, exact external notional budgets, a basic EMA Anchor research kernel, and a **Bounded Deterministic Grid Planner** enforcing strict level limits (`1..=20`), checked-Decimal cumulative exposure caps, and an anti-Martingale multiplier ceiling (`<= 1.5x`). [Analytics guide](ANALYTICS.md).

*Next: shared deterministic live/replay planner integration and multi-strategy net-position ownership.*

<a id="cognition"></a>
<img src="docs/assets/head-cognition.svg" width="100%" alt="03 COGNITION — Adaptive context" />

**Remember with provenance.** Provides source-separated strategy/regime attribution, recency-weighted statistics, effective sample counts, strictly prior-outcome shadow-policy evaluation, **zero-lookahead causal market-regime inference** (`TrendingUp`, `TrendingDown`, `MeanRevertingRange`, `HighVolatilityTurbulent`), and durable original entry-risk persistence across restarts. Unknown net outcomes remain excluded from learning and compounding. [Method & limits](ANALYTICS.md#cognition--strict-prior-outcome-shadow-evaluation).

<img src="docs/assets/cognition-synthetic-workspace.png" width="100%" alt="Actual native COGNITION chart using an explicitly simulated synthetic rendering fixture" />

*Capture uses the explicitly labelled [synthetic UI fixture](docs/assets/cognition-synthetic-render-fixture.json) solely to demonstrate rendering — not live returns or profitability evidence.*

<a id="aegis"></a>
<img src="docs/assets/head-aegis.svg" width="100%" alt="04 AEGIS — Persistent risk authority" />

**Protect the boundary.** Independent risk authority enforcing persistent equity high-water marks, drawdown breakers with explicit audited rearm, immutable risk policies, transactional pending-exposure reservations, scoped terminal-entry reconciliation, offline portfolio concentration/correlation diagnostics, and a **checked-Decimal liquidation-distance & multi-shock margin stress matrix** (`-5%` to `-35%` simultaneous adverse shocks). [Risk management](RISK_MANAGEMENT.md).

*Only explicitly standard Hyperliquid account abstraction (`disabled`) is supported for valuation. Unknown, unified, and portfolio-margin modes fail closed. Next: native protective exchange orders and full live margin qualification.*

<a id="nexus"></a>
<img src="docs/assets/head-nexus.svg" width="100%" alt="05 NEXUS — Execution and evidence" />

**Commit facts before taking the next step.** Journals durable UUID/cloid intents atomically with risk reservations, coordinates durable per-signer nonces across processes, retains pre-signing unsigned MessagePack actions and signing preparation metadata (never storing keys or signatures), validates exact native fill/residual acknowledgments, and provides read-only offline forensic inspectors (`status-history`, `wire-history`, `intent-evidence`). [Hyperliquid integration](HYPERLIQUID_INTEGRATION.md).

*Next: complete round-trip fee/funding net settlement, broader cloid/fill stream recovery, and authenticated control IPC.*

<a id="oracle"></a>
<img src="docs/assets/head-oracle.svg" width="100%" alt="06 ORACLE — Historical simulation" />

**Make the model explicit.** Deterministic single-instrument candle replay with next-bar entries, two-leg fees/slippage, conservative stop-first handling, adverse stop-gap pricing, rolling disjoint held-out validation across explicit cost scenarios, and **historical dataset integrity & FIPS 180-4 SHA-256 provenance auditing** (detecting timestamp reversals, interval gaps, OHLC inversions, and return spikes). [Simulation contract](BACKTESTING.md).

<img src="docs/assets/oracle-validation-workspace.png" width="100%" alt="Actual native ORACLE held-out validation workspace before dataset input" />

*Model limits: full fills and fixed costs; no funding, order-book queue, partial-fill, latency, or portfolio-margin simulation yet.*

<a id="genesis"></a>
<img src="docs/assets/head-genesis.svg" width="100%" alt="07 GENESIS — Bounded evolution" />

**Search, measure, propose.** Seeded CPU evolutionary parameter search over Oracle with mutation, crossover, deduplication, return/drawdown/fee Pareto filtering, immutable resumable generation checkpoints, and strictly later frozen-frontier held-out assessment. [Optimization contract](OPTIMIZATION.md).

<img src="docs/assets/genesis-held-out-workspace.png" width="100%" alt="Actual native GENESIS frozen-frontier held-out assessment workspace before data input" />

*Research proposals never deploy automatically to live trading.*

---

<a id="architecture"></a>
## Architecture & Execution Pipeline

<img src="docs/assets/architecture.svg" width="100%" alt="HYDRA Project Leviathan architecture showing WGPU/Glow cockpit, Ratatui TUI, CLI engine, trading core, independent research, Treasury and Evolution, SQLite evidence, and Hyperliquid boundaries" />

<img src="docs/assets/execution-pipeline.svg" width="100%" alt="Execution pipeline from observation through authorization, atomic journaling, bounded submission, and exact confirmation" />

| Safety Invariant | Implemented Behavior |
| :--- | :--- |
| **Live Authorization** | `ENABLE_LIVE_TRADING` is authoritative; `--live` cannot override `false`; cockpit boots `DORMANT` |
| **Atomic Admission** | Risk reservation and durable execution intent commit together in one SQLite `IMMEDIATE` transaction |
| **Explicit Uncertainty** | Ambiguous acknowledgments and unknown net settlement preserve evidence and block new exposure |
| **Account Ownership** | Persistent database account binding plus OS file locks prevent conflicting local controllers |
| **Credential Isolation** | Private signing keys use Windows DPAPI encryption (`CryptProtectData`) on Windows or strict `0700`/`0600` owner-only permissions on Unix; zero key logging or exfiltration |
| **No Withdrawals** | Automatic withdrawals and arbitrary wallet transfers are structurally absent |

[Architecture](ARCHITECTURE.md) · [Hyperliquid Integration](HYPERLIQUID_INTEGRATION.md) · [Risk Management](RISK_MANAGEMENT.md)

---

<a id="quick-start"></a>
## Installation & Local Quick Start

### Windows Native Application (`HYDRA-Leviathan-Windows-x64.exe`)

1. Open the repository's [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases) section and select the Latest public release (**`v1.19.0 | PROJECT EQUILIBRIUM — AUTHORITATIVE RUNTIME, LABORATORY & OPERATIONAL VALIDATION`**).
2. Download **`HYDRA-Leviathan-Windows-x64.exe`** and the release's **`SHA256SUMS.txt`** manifest.
3. Verify the executable integrity before launching:
   ```powershell
   Get-FileHash .\HYDRA-Leviathan-Windows-x64.exe -Algorithm SHA256
   ```
4. **Double-click `HYDRA-Leviathan-Windows-x64.exe`** to launch directly into the living seven-headed `WGPU 3D PBR` Spatial Consciousness sanctuary (Windows SmartScreen may display an unsigned-binary notice).
   - Optional CLI compatibility flags: `--mode spatial|classic`, `--orbit <deg>`, `--quality cinematic`, `--head 0..6`, `--renderer glow` (OpenGL fallback), `--renderer software` (CPU WGPU fallback), `--fullscreen`, `--treasury`, `--updates`.
   - Startup logs and crash diagnostics are written to `%LOCALAPPDATA%\Hydra\logs\`.

### Linux x86_64 Headless Engine & CLI

Obtain the Linux package and checksum manifest from [GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases), verify, and extract:

```sh
sha256sum --check hydra-1.19.0-linux-SHA256SUMS.txt
mkdir hydra-1.19.0 && tar -xzf hydra-1.19.0-x86_64-unknown-linux-gnu.tar.gz -C hydra-1.19.0
cd hydra-1.19.0
./hydra --version
./hydra --no-banner qualify-campaign
./hydra --no-banner watchdog-check
./hydra --no-banner pilot-readiness --json
./hydra --no-banner certification-status
./hydra --no-banner config-check
./hydra paper-service list
```

### Build From Source (`main`)

Requires Rust **1.94 or newer** (Windows MSVC is the verified native desktop target):

```sh
git clone --branch main https://github.com/ShamelesAbyss/Hydra.git
cd Hydra
cargo build --locked --release --bin hydra
cargo build --locked --release --features desktop-wgpu --bin hydra-cockpit
cargo test --locked --features desktop-wgpu --all-targets
cargo fmt --check
cargo clippy --locked --all-targets
```

### Local Offline Research & Read-Only Diagnostics

No wallet credentials or exchange connectivity are required for offline telemetry, history inspection, or Oracle/Genesis research:

```powershell
.\hydra.exe init-history --db data/hydra.db
.\hydra.exe telemetry --db data/hydra.db --limit 100
.\hydra.exe --config config/strategies.toml backtest --candles historical-candles.json
.\hydra.exe --config config/strategies.toml optimize --candles historical-candles.json
```

Environment templates live in [`.env.example`](.env.example) and strategy parameters in [`config/strategies.toml`](config/strategies.toml). Keep secrets strictly outside version control.

---

<a id="readiness"></a>
## Development Status, Verification & Readiness

| Verification Gate | Current Verified State |
| :--- | :--- |
| **Offline Regression Suite** | **565 passing offline desktop-wgpu tests** (`cargo test --locked --features desktop-wgpu --all-targets`) + **519 passing headless tests** on both Windows and WSL Ubuntu Linux (`cargo test --locked --all-targets`), covering `Project Sovereign Autonomy` (`sovereign_autonomy_e2e` dual-network isolation, auto-proposed boundaries, `FundingAwareCarry`, autonomous Testnet lifecycle, `PauseNewEntries`/`ResumeEntries`, decision explainability, COGNITION 5-loss auto-disablement, cross-scope refusals, `TaskRegistry`/`ResourceMonitor`), `true_awakening_e2e`, `fang_parity`, `awakening_acceptance`, `TrustStore`, `account_stream`, `monitored_pilot_suite`, `equilibrium_e2e`, `sentinel_faults`, `convergence_e2e`, `sovereignty_suite`, `immortality_suite`, `live_gate_adversarial`, 96-bone 3D PBR WGPU renderer, and Leviathan Evolution |
| **Renderer & Fallback** | Verified native `WGPU 3D PBR` Spatial & Classic rendering (`--features desktop-wgpu`) plus Glow compatibility build (`cargo check --locked --features desktop`) and `catch_unwind` fallback |
| **Formatting, Clippy & Policy** | `cargo fmt --check`, `cargo clippy --locked --all-targets`, memorial verification, and automated GitHub compliance check pass |
| **Dependency Audit** | `cargo audit` passes with **0 vulnerability entries** and 1 known Chrono maintenance warning (zero advisory ignores) |
| **Signing Conformance** | 8 offline cross-language fixtures verified against published official Hyperliquid Python SDK constants |
| **Live-Trading Certification** | **Not certified.** No real exchange orders, credential probes, or transfers were executed during development; unattended `AWAKENED` mode remains locked |

Remaining measurable acceptance gates before `v2.0.0` restricted monitored pilot are tracked strictly in [`READINESS_V2.md`](READINESS_V2.md) and [`MILESTONE_MATRIX.md`](MILESTONE_MATRIX.md) (no fixed calendar timers): **Project Sentinel (`v1.17.0`)** end-to-end watchdog supervision, functional public-market paper lifecycle, verified historical OOS strategy acceptance, Hyperliquid testnet exchange qualification, and explicit owner authorization.

---

<a id="atlas"></a>
## Engineering Atlas

| Operate & Verify | Architecture & Research |
| :--- | :--- |
| [Project Status & Handoff](PROJECT_STATUS.md) | [System Architecture](ARCHITECTURE.md) |
| [Release Notes](RELEASE_NOTES.md) | [Implementation Plan](IMPLEMENTATION_PLAN.md) |
| [Changelog](CHANGELOG.md) | [Milestone Completion Matrix](MILESTONE_MATRIX.md) |
| [Test Results](TEST_RESULTS.md) | [Capability Ledger](FEATURE_PARITY.md) |
| [Cockpit Guide](COCKPIT_GUIDE.md) | [Leviathan Visual Campaign](VISUAL_CAMPAIGN.md) |
| [Hyperliquid Integration](HYPERLIQUID_INTEGRATION.md) | [HUNTER Radar Guide](HUNTER.md) |
| [Risk Management (AEGIS)](RISK_MANAGEMENT.md) | [Offline Analytics (FANG / COGNITION / AEGIS)](ANALYTICS.md) |
| [Dependency Audit](DEPENDENCY_AUDIT.md) | [ORACLE Simulation Contract](BACKTESTING.md) |
| [Contributing & Branch Policy](CONTRIBUTING.md) | [GENESIS Optimization Contract](OPTIMIZATION.md) |
| [Engineering Guidance](AGENTS.md) | [Road to HYDRA 2.0](ROADMAP_V2.md) |
| [MIT License](LICENSE) | [Live-Trading Readiness Matrix (v2.0.0)](READINESS_V2.md) |

---

<div align="center">

**SEVEN HEADS. ONE HEART. ONE TREASURY. CONTINUOUS EVOLUTION.**

Native Rust · Durable Evidence · Deliberate Execution

[GitHub Releases](https://github.com/ShamelesAbyss/Hydra/releases) · [Authoritative `main`](https://github.com/ShamelesAbyss/Hydra/tree/main) · [Issues](https://github.com/ShamelesAbyss/Hydra/issues)

</div>

---

### In Loving Memory of Ashlan Haley Rapponotti

*June 21, 2003 – November 13, 2026*

For the beautiful woman who listened to my passions, believed in me, and made my world a happier place simply by being part of it.

Every creation, every discovery, and every milestone reached carries a piece of my heart dedicated to you.

**Forever loved. Forever missed. Forever remembered.** 💜
