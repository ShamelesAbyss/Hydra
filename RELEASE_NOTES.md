# v2.2.10-rc.1 | ASCENDANT LEVIATHAN HANDOFF

Engineering prerelease for Antigravity. Desktop startup remains dormant.
The production trading lifecycle still needs operational verification.

## Implemented since v2.2.9

- Awaken schedules initial and recurring research and public-paper
  preparation under the same host resource budget. Testnet research
  resumes after wallet verification, and configured wallets require
  verified discovery and at least one selected market.
- Wallet-scoped research uses verified available capital for candidate
  ranking and historical holdout. ORACLE uses recorded market order
  minimums and includes entry fees in its budget check. Research results
  are discarded if the wallet, signer or collateral changes. FANG holds
  new-entry planning when any open position cannot be valued.
- Awaken binds owner approval to verified wallet identity, available
  collateral, reviewed limits, strategy and risk digests. Reviewed
  activation can wait through transient startup recovery within its
  deadline. The Testnet proof trade checks the wallet and signer before
  loading the signer and again before submission.
- Testnet and engine recovery independently verify replacement stop
  identity, side, quantity and trigger before removing original
  protection. Recovery retains a verified stop even if an outdated order
  is listed first. The Hyperliquid adapter classifies native stop losses
  separately from take-profit and ordinary orders. Failed venue read-back
  holds new entries and reports protection as unverified.
- Testnet proof retries fill and funding reads after cleanup without
  resubmitting trades. The settlement engine corroborates fully
  attributed exit PnL against observed fills and known fees. The
  authenticated artifact distinguishes a functional pass from verified
  settlement of the full closed quantity. Readiness preserves access
  to Testnet verification while financial settlement remains unverified.
- The cockpit drops directly to Low scene quality after sustained severe
  cadence loss. A clean Windows Treasury sample reached a 17.07 ms median
  update interval at the 60 Hz target, with a 161.81 ms maximum gap.

## Verification before handoff

At the wallet-replacement checkpoint, 372 desktop library tests and 10
controlled autonomy and activation tests passed. The subsequent
incomplete-exposure change passed eight controlled autonomy and
activation tests. A Windows WGPU build opened Treasury in a clean
profile. The sustained preview and owner-reported 9 FPS scenario remain
unverified. Exact-tag packaging and publication are tracked by GitHub
Actions. See TEST_RESULTS.md and SOVEREIGN_LEDGER.md for the scoped evidence.

## Where to resume

The last implementation commit before this release preparation is
`a5ff737`. Start with the active Ascendant Leviathan objective and the
current sections of MILESTONE_MATRIX.md, TEST_RESULTS.md and
SOVEREIGN_LEDGER.md. Work directly on main.

1. Verify this tag's CI and independently check the published Windows
   standalone, portable ZIP, Linux package, source archive and Evolution
   manifest against the checksums. Exercise the clean-profile standalone
   and the upgrade from v2.2.9 through Evolution. The release signing key
   remains unconfigured. The existing explicit checksum-only fallback
   and verification gates still apply.
2. For full v2.2.10, walk through Windows Treasury, Awaken, approval and
   authorized Testnet activation. Check startup recovery under real
   authenticated status. Retest sustained WGPU pacing and capture
   with the workload that produced the 9 FPS report.
3. Demonstrate an authorized Testnet round trip with actual fill IDs,
   confirmed native protection, replacement, closure, zero residual
   orders and positions, fee and funding coverage, and authenticated
   net settlement. Controlled tests cannot supply this evidence.
4. Before v3.0.0, verify the full wallet-to-execution loop, repeated
   background strategy cycles, adaptive sizing as account equity changes,
   settlement-driven learning and recovery after interruption. Keep
   Mainnet disarmed during development and retain explicit owner approval.

Ashlan Haley Rapponotti's permanent memorial remains the final README
section and is checked by the release workflow.

## v2.2.9 | COCKPIT AND SUPERVISION

- A visible cockpit retains its configured frame cadence when a capture tool or
  another application takes keyboard focus. Minimized windows still use a
  lower repaint rate. The history worker checks missing sources and computes
  telemetry comparisons off the render thread.
- The cockpit clears stale history after a source change, including a switch
  made while a read is already underway.
- Queued activation is tied to the reviewed supervisor worker. Watchdog
  replacements start in observation and refuse renewals for earlier sessions.
- Testnet proof requires confirmed flatness and empty resting-order state
  before qualification. The standalone public-paper worker rejects offline
  demo and historical replay sessions. A completed paper run is verified
  against its own session fingerprint.
- Windows CI exercises the packaged paper worker and retains the optimized
  cockpit executable and checksum for exact-commit verification.

This maintenance release preserves explicit operator approval and the existing
execution safeguards. Funded Windows activation, exchange-backed Testnet
execution and sustained preview capture remain open verification items.

## v2.2.8 | OPERATIONAL RELIABILITY

- Evolution prepares updates in a background worker and rechecks maintenance
  readiness before starting the handoff. Leaving the workspace cancels the
  pending restart. If installation fails, Evolution reports the failure and
  restores the previous executable from a verified copy when available.
- Cockpit timing shows p99 and maximum UI update intervals. Periodic engine
  status probes and research artifact checks run off the render thread.
- Automated Testnet proof holds an exclusive wallet lock and selects a flat
  market with an entry that fits the proof budget and venue precision.
- The decision feed explains when a strategy is waiting for a setup, why
  FANG rejected a candidate, and how the displayed market regime was chosen.
- COGNITION uses risk bound to the actual trade. Shadow research interrupted
  by engine load can retry once capacity returns. Expired evidence stops
  displaying as verified at its recorded deadline.

The patch preserves explicit approval and the existing execution safeguards.
Funded Windows activation, real Testnet execution and comparative native
frame pacing under load remain unverified.

## v2.2.7 | COCKPIT AND QUALIFICATION

- The cockpit adapts scene detail to the current frame cap. WGPU timing
  diagnostics share the normal frame submission, and small canvas resizes
  reuse offscreen render targets within 32-pixel size buckets.
- Autonomous research selects one strategy family using development data
  before evaluating its independent holdout. A trusted record is required
  for a qualified status. Network switches discard previous research results,
  and configuration digests are checked before a result can be applied.
- Awaken Leviathan can start Testnet strategy research from the main
  preparation flow. Wallet refreshes preserve approved boundaries when
  available capital is unchanged. Queued activation rechecks Treasury
  readiness before dispatch.
- The worker applies supervision renewals to the intended session and
  checks for revocation of that session's qualification evidence.
- Testnet proof honors the entered budget, including estimated fees, and
  reports interrupted runs in the cockpit.

Funded Windows activation, exchange-backed Testnet execution and unattended
Mainnet certification remain unverified. Comparative frame pacing under
native Windows GPU load remains unmeasured.

## v2.2.6 | SUPERVISED OPERATIONS

- The supervised worker schedules shadow research during an active grant,
  independently of the cockpit. Grant replacement, revoked supervision, and
  slow engine ticks cancel work. Shadow results cannot authorize deployment.
- FANG ranks candidates within the approved strategy and instruments, then
  sizes them down to remaining planning capacity. The cockpit explains a
  below-minimum candidate and the engine enforces venue precision and risk.
- The cockpit checks worker recovery, protective stops and fresh engine
  progress before dispatching approved consent. Renew Supervision Lease uses
  the worker's reported session ID and still requires an operator click.
- The renderer refreshes performance summaries four times per second while
  recording every frame. Adaptive detail reacts to long frame times.

The release retains explicit owner consent and all exchange and recovery
gates. Offline coverage includes the $19.88 fixture and supervised lifecycle.
Funded Windows activation and exchange-backed Testnet execution remain
unverified. The render changes have no measured preview playback result.

## v2.2.5 | AUTONOMOUS LEVIATHAN

- Awaken Leviathan starts wallet discovery, historical research and public-paper
  preparation from the Windows cockpit. Session consent is tied to the selected
  network, strategy and risk policy.
- The cockpit schedules fresh research every 15 minutes while open and defers it
  under host load. Candidates stay in shadow while an approved strategy is in use.
  Valid saved configurations can be restored without importing files.
- HUNTER ranks markets from the same venue discovery response Treasury already
  uses. The suggested scope filters candidates by the lot size, order minimum and
  estimated entry fees. The $19.88 offline case uses a 1x ceiling.
- The supervised engine sizes entries down to available collateral and remaining
  approved exposure before applying venue precision and final risk checks.
- The worker waits for a clean recovery tick before accepting a grant. The
  cockpit expires a pending request if the worker never becomes ready. The
  decision feed explains when exchange size and price rules prevent an order.

The standalone, portable package and Evolution manifest are distributed through
GitHub Releases. Exchange-backed Testnet proof still requires a separately
authorized Testnet wallet. Funded Mainnet activation and unattended certification
remain unverified. Research scheduling currently runs in the open cockpit.

## v2.2.4 | RESTRICTED ACTIVATION PREPARATION

- Prepare Leviathan displays the historical strategy, public paper and Testnet
  evidence individually and points to the corresponding cockpit controls.
- Treasury mode cards stack vertically and active-session controls wrap on narrow layouts.
  The evidence badge reports evidence status separately from session eligibility.
- Activation checks for a compatible supervised worker before sending a grant
  request. The historical research result only selects a Mainnet strategy when
  it qualified on the selected network.
- Suggested boundaries use the lower of equity and available collateral. The
  minimum-capital Mainnet proposal caps leverage at 1x.
- Windows and Linux CI fixtures use bounded timing and consistent synthetic
  timestamps for Watchdog revocation and settlement acceptance checks.

Restricted Mainnet still requires current genuine evidence, a verified protected
wallet, owner consent, an active Watchdog, and successful engine safety checks.
Unattended Mainnet certification remains pending. Paper lifecycle and Testnet
proof still require their respective cockpit controls.

## v2.2.3 | REMOVE OPERATIONAL FRICTION

Evolution offers owner-approved checksum-only installation for unsigned official GitHub Windows packages. Signed installation requires a pinned public key and compatible signed release provenance. Incomplete or invalid advertised signatures are ineligible. Windows replacement waits for cockpit exit, checks the staged bytes, preserves a backup, and restores the previous executable on detected early startup failure. Active engine registrations and pending activation block in-place replacement.

Clients shipped without a pinned key cannot authenticate signed releases through their existing automatic updater. Installing a trusted bootstrap build is required for that transition. The checksum-only route is available from this version onward. The Sovereign Intelligence campaign remains in progress.
