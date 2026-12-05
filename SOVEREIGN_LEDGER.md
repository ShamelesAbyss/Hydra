# Sovereign Intelligence development ledger

| Phase | Progress | Remaining acceptance |
|---|---|---|
| A | Treasury rejects failed or incomplete market discovery and refreshes boundary proposals. Treasury routes Awakening to the existing supervised control panel, available without local history. | Verify the complete Windows onboarding and activation walkthrough, bind approval to the canonical configuration and validate startup and emergency queue behavior. |
| B | Existing engine, Testnet grant and settlement paths provide the integration baseline. | Validate ranking and sizing against account and market evidence. Demonstrate authorized Testnet lifecycle, protection, recovery and settlement. |
| C | Existing research, shadow policies and risk controls provide the baseline. | Validate strategy parity, bounded directional inventory and capital preservation against independent data. |
| D | Public-wallet reconstruction remains a research requirement. | Implement provenance-aware reconstruction and independent hypothesis validation in ORACLE and GENESIS. |
| E | Prior v2.2.1 release and memorial remain preserved. | Run sustained desktop and offline integration drills, verify exchange evidence separately, then build, check and publish release artifacts. |

Checkpoint f4bd176 passed the focused market-metadata regression, the seven prior
Treasury tests, a Windows WGPU compile check, and memorial/distribution checks.

Next inspect the launch and authorization path in the control panel and the worker
acknowledgment path. Exercise a local test from an empty-history cockpit through
wallet discovery, owner review and supervised activation. Track actual Testnet
evidence separately from fixtures. Development does not use owner credentials or
submit real-money orders.

Supervised startup now compares the worker's reported strategy and risk digests
with the pending approval. Mismatched readiness cancels the request. The command
bar's emergency suspension also invalidates pending activation. Windows WGPU
compile check passed. Next verify this policy in a supervised offline walkthrough,
then address IPC queue saturation and the owner approval UI.

The cockpit now offers explicit approval of reviewed session boundaries instead of
retyping consent. Approval is consumed on Start and checked against the full limits,
canonical consent and strategy/risk digests. Activation also requires verified
wallet discovery and suppresses duplicate pending starts. Windows WGPU compile
check passed. Run the offline supervised refusal suite and verify the UI with
changed limits and a worker digest mismatch. Next address emergency queue priority.

The supervised activation refusal fixture passed. The intermediate 2.2.2
Operational Awakening Hotfix is distinct from final Sovereign Intelligence
target 2.3.0. Its release workflow prepares a draft, uploads and checks the
complete asset list, then publishes after tag, audit, Windows and Linux jobs pass.
Evolution compatibility will be verified against the published release separately.

Evolution trust finding: the shipped v2.2.1 client has no pinned release public
key. Its existing policy can discover and checksum-stage an unsigned release
but locks automatic replacement. Signed automatic updates require an authorized
release signing key, signatures produced outside the repository, and a trusted
client build with that public key pinned. No updater safety checks were changed.
Tagged v2.2.2 release workflow: https://github.com/ShamelesAbyss/Hydra/actions/runs/46840210029.

IPC now ignores responses from prior network selections, including a switch away
and back. Queued requests still target the network chosen when sent. Emergency
command priority and cancellation of unsent activation requests remain separate
work. Keep the next changes on main without modifying the v2.2.2 tag.

## v2.2.3 updater checkpoint

The release workflow accepts a repository release public-key variable and a
protected release signing secret. It compiles the signer before exposing the
secret and refuses a key mismatch or a signature that the updater cannot verify.
A matching trusted key has not been provisioned. Existing unpinned installations
require a trusted bootstrap build to authenticate future signed releases.

The Windows Evolution UI can request an explicit checksum-only install of an
unsigned official standalone package. Advertised signature failures are blocked.
The handoff checks that the cockpit exited, rechecks the staged and copied bytes,
and uses atomic replacement with early-startup rollback. Registered engines and
pending activation block installation. The full process handoff still needs a
Windows walkthrough using disposable copies.

Remaining friction audit: verify engine shutdown and activation under queue
pressure, explain stale registrations, test the restart and rollback path with
the official artifact, and trace manual research and qualification prerequisites
from the primary cockpit. Continue the v2.3.0 phase ledger above.

Windows disposable handoff fixtures passed: altered bytes were refused before
replacement, and an executable that exited during startup triggered rollback to
the original SHA-256. Six Evolution tests passed on 2.2.3. Actual GUI installation
and trusted signing key provisioning remain separate verification steps.

Release v2.2.3 is frozen at ff30046; tagged verification runs under
https://github.com/ShamelesAbyss/Hydra/actions/runs/46847225941. Confirm publication,
the standalone SHA-256 and its official asset listing before claiming delivery.
To enable signing, provision a dedicated secp256k1 release key outside Git,
put its SEC1 public key hex in the repository variable HYDRA_RELEASE_PUBLIC_KEY,
and place the private scalar hex in the protected Actions secret
HYDRA_RELEASE_SIGNING_KEY. Never use a trading wallet key for release signing.

The disabled-control audit started with pause, resume, graceful shutdown, research,
Testnet proof and controlled close. These controls now explain prerequisites on
hover. Remaining work includes emergency queue priority and making qualification
prerequisites accessible through the primary cockpit workflow.

The v2.2.3 verify run failed the Windows WGPU settlement acceptance fixture at
the verified learning sample assertion. The fixture now timestamps synthetic
entry and exit fills on the same clock as the engine tick and injected funding.
Production settlement rules and the assertion are unchanged. Retain existing
tags. If the v2.2.3 tagged workflow fails too, use a fresh patch tag for the
corrected release and verify all artifacts before promoting it.

Windows WGPU awakening acceptance passed locally, including ten consecutive
passes of the corrected settlement case. Follow-up Ubuntu CI exposed a separate
Watchdog timing issue in the test: it asserted before the periodically scheduled
revocation completed. The test now polls within a bounded deadline and still
requires revocation and a Watchdog block reason. The original v2.2.3 release run
passed Windows tests and proceeded to the optimized WGPU build.

GitHub published v2.2.3 with seven assets, including the Evolution manifest.
The standalone Windows executable matched the published SHA-256
`f351a38c2a68a019d87a00649248c3a09fda55ae992214ff5b892fa50e8211b2`.
All four jobs passed on main at `4372f58`.

### Restricted Mainnet activation preparation

- Treasury verification establishes the wallet and available capital. It does
  not establish settlement, a profitable strategy, or permission to trade.
- The production worker validates the protected signer, account, reviewed
  policy and strategy digests, explicit boundaries, live Watchdog, and
  suspension state. It checks the build-bound TrustStore directly for
  Historical OOS, Public Paper Lifecycle, and Testnet Execution Proof. The
  older EvidenceRegistry checklist does not authorize production grants.
- Prepare Leviathan now exposes each TrustStore result and the associated
  action. Historical research can run from the main control panel, and a
  rejected Mainnet result or a result from another network cannot replace the
  active strategy. Public paper evidence comes from a clean stopped service
  with at least three committed cycles. Testnet proof requires its own
  authorized wallet and the dedicated Testnet control.
- An observation worker cannot receive a restricted grant. The cockpit
  explains when a connected worker must shut down before activation. The
  worker keeps authoritative recovery and settlement checks in force.
- Suggested boundaries use the lower of verified equity and withdrawable
  collateral. The minimum-capital Mainnet proposal uses a 1x limit.
  Order precision, protection and available margin still govern admission.
- Remaining: automatically coordinate paper evidence collection and refresh,
  verify the preparation and activation transitions end to end in the
  Windows cockpit, and independently verify a new release. Unattended
  certification remains pending.

The v2.2.4 Windows cockpit opened dormant on a fresh profile. Treasury's
stacked operational cards were visible, the activation card opened Command
Overview, and switching from Testnet to Mainnet exposed the distinct blocked
readiness checks. The smoke used no wallet credentials or exchange orders.
Tag v2.2.4 points to `3bb9fba`.

GitHub Actions run `46870126563` passed all jobs and published v2.2.4 as
Latest. An independent download matched the published SHA-256 and Evolution
manifest for the standalone executable, Windows portable ZIP, Linux package
and exact-tag source ZIP. The downloaded standalone opened on Windows in
DORMANT mode with a fresh profile and no wallet. The executable SHA-256 is
`5b53fb77a91b28c1b669fc71119e88dbd42a0658539e318f25d0fdbe43212eba`.

### Main development after the v2.2.4 tag

Prepare Mainnet starts missing historical and public-paper tasks. The paper
task uses a separate SQLite session, public endpoints and a bounded run. It
requires at least three committed cycles and a valid TrustStore record before
reporting success. The ordinary Synapse session and its service are independent.
The Testnet proof action still requires the owner's authorized Testnet vault.
Research artifacts are named by network and configuration digest so a later
rejected candidate cannot overwrite material already selected for deployment.
Concurrent producers serialize TrustStore key initialization with a filesystem
lock, then reuse the initialized key. Running historical and paper preparation
together on a clean profile cannot replace the key used to MAC either record.

The pilot-capable worker now waits for a completed engine tick and an
explicitly clean recovery result before accepting a grant. A connected
Watchdog and initialized IPC listener alone cannot establish recovery. The
cockpit waits for that first tick before forwarding a pending consent and
exposes recovery holds in the existing entry-gate status.

Mainnet preparation first attempts to restore a previously saved strategy.
It recomputes the configuration digest and requires valid, unexpired,
unrevoked historical evidence for this build before selecting it. If no
saved configuration qualifies, preparation starts a fresh research run.
The preparation panel also opens the isolated Testnet proof controls without
starting a probe or changing a grant. The saved-strategy test passes for a
current record and refuses the same configuration after revocation.

### v2.2.5 cockpit integration

The main cockpit uses one Awaken Leviathan control for available preparation
and explicitly authorized startup. Preparation invokes read-only wallet
discovery and starts missing Mainnet historical and paper tasks independently.
The cockpit displays verified collateral, equity and the full discovery count,
with the session approval next to preparation. The existing digest-bound
consent, recovery and Watchdog checks still govern grant dispatch.

Remaining acceptance includes background research independent of the cockpit,
affordable market sizing against venue precision, and the full Windows operational
lifecycle. Testnet exchange evidence requires an authorized sandbox wallet.

Awaken now enables a periodic preparation pass in the running cockpit. Every
15 minutes, when host load permits, it runs fresh research and retries missing
Mainnet paper qualification. A reviewed or engine-bound strategy keeps its
configuration while new candidates are studied in shadow. Network changes,
emergency suspension, shutdown and the background stop control disarm the
schedule. This does not establish research continuity after the cockpit closes.
The decision feed now reports orders skipped by the venue precision and
minimum-notional checks. The checks themselves are unchanged.

Clean-profile Windows GUI smoke showed Awaken opening wallet setup while
remaining dormant, the next research check in Command Overview, and emergency
suspension clearing that countdown. No credential or exchange probe was used.

Treasury now passes its public discovery payload through HUNTER's market
ranking. The suggested scope takes up to four eligible markets whose smallest
valid lot multiple reaches the minimum and fits the existing order ceiling at
the discovery mark including estimated entry fees. For the smallest Mainnet
envelope, the suggestion reserves one cent for that fee when collateral allows.
Leverage and loss limits stay fixed. An empty result leaves the scope empty and
explains why.
The screen uses decimal venue marks and size precision. Final execution still
checks the actual order price, quantity, fees, collateral and risk controls.
The offline $19.88 fixture exercises a market that fits at 1x and a market
whose next lot exceeds the order cap.

The engine now reduces an entry candidate against the most restrictive
remaining fee-inclusive budget across verified withdrawable collateral,
pending exposure, and the approved order, position, aggregate and allocation
limits. It rounds at venue precision and never increases a below-minimum
candidate to force an entry. The $19.88 execution-sizing unit fixture covers
a valid $10 order with an estimated fee and rejects insufficient headroom.

Pending startup consent expires after 90 seconds without a ready supervised
worker, and a failed spawn clears it immediately. A retry requires review
of the current scope before dispatch.

After the v2.2.5 tag, the supervised worker gained a separate shadow research
schedule. It uses public data and the worker's configured network and symbols,
and leaves output under the worker root. It runs while a grant is active even
after the cockpit closes. Lost supervision, suspension, grant expiry or slow
engine ticks signal cancellation. The worker does not publish qualification
evidence or deploy its shadow candidate. The cockpit handles preparation before
activation and avoids launching a duplicate periodic research cycle during a grant.

GENESIS now observes the worker's cancellation flag between candidate
evaluations, generations, and held-out runs. A cancelled campaign yields no
partial report for ORACLE or strategy selection.

The supervised research timer is scoped to the grant session ID. Replacing a
grant cancels the earlier campaign and starts a new interval. An offline
clock-driven test covers the first due run, busy work, slow ticks, replacement,
and revocation without calling the exchange.

GitHub Actions run `46956445545` published v2.2.5 from `404c5fb`.
All five jobs passed. The four public packages matched the published checksums
and Evolution manifest. The downloaded Windows standalone opened the main
GUI on a fresh profile. Its SHA-256 is
`f1e881bd44d4af89db31f6a37ed6780a22b590e2feef5657baafb6b015d8c13c`.
Worker-owned shadow research and its cancellation and timer follow-ups are
on main after the release tag.

The cockpit resolves the reviewed strategy ID against the loaded executable
families and displays that ID before approval. The worker independently
refuses unsupported strategy IDs. FANG filters candidates to the active grant
strategy and instruments before they compete for planning capacity, while
the final execution authority and AEGIS gates still check the chosen order.

The Windows cockpit records each frame, but refreshes display percentiles,
resource telemetry and external task summaries at 4 Hz. The render path reads
cached measurements. Adaptive scene quality considers sustained slow median
cadence and long-tail stalls, and waits for a stable tail before raising detail.
Resolving the approved family no longer allocates a strategy list on each
frame, and the default configuration digest is computed once per process.

Supervised FANG arbitration now sizes a candidate down to the remaining
symbol and portfolio budgets instead of discarding it before the engine
can apply lot rounding and fee-aware sizing. Offline and research callers
retain strict rejection of oversized inputs. A plan remains advisory and
entry prices, minimum notional and protections are checked at execution.

The cockpit explains when the current strategy's sizing formula is below
the venue minimum at verified equity. It uses the same calculation as FANG.
The default configuration yields $2.98 on the offline $19.88 fixture, so
an affordable market in Treasury does not by itself imply an admissible order.

The scoped planning CI regression showed that excluding a market before
ranking erased a rejection expected by the pilot lifecycle contract. FANG
now retains the rejection for telemetry without ranking the candidate.
Planning checks grant validity against the engine tick's decision time.

The cockpit now reports the worker's activation hold before sending consent:
missing supervision, suspension, an observation-only worker, incomplete
recovery, unsettled intents or missing protective-stop verification. A pending
startup also compares the current limits and strategy digest with the approved
scope before dispatch. The worker remains authoritative for activation.

The cockpit renews supervision using the active session ID from the worker
response. The renewal button still requires an explicit click, and the worker
validates the exact session and lease. The editable session ID was removed.

Worker activation now also requires a completed tick within 30 seconds.
The cockpit explains the stale-tick hold, and the worker independently checks
freshness at authorization time. Offline tests check missing, future and
expired tick timestamps.

The v2.2.6 candidate packages the verified main changes since v2.2.5.
Its release notes distinguish offline lifecycle coverage from exchange proof
and record the limits of the current Windows performance measurements.

After the v2.2.6 tag, supervision renewal was reduced to one authenticated
mutation for the requested grant. The engine no longer replays a renewal
timestamp on its next tick, where it could extend a later session. The
controlled-transport fixture also checks refusal of an unrelated session ID.

Mainnet grant issuance now caps the session and supervision deadline at
the earliest expiry of its verified historical, paper and Testnet evidence.
Supervision renewal remains bounded by the session expiration. The
controlled-transport regression mints a grant near evidence expiry and
checks both deadlines and the refusal at expiry.
An expired supervision lease now requires fresh authorization even when the
session duration has time left. A renewal cannot race the next worker tick
to revive an expired grant.

Mainnet grants retain the exact trusted record IDs used at issuance. The
worker checks recorded revocations at tick boundaries, throttled to once
every two seconds per session, and revokes the matching grant before entry
planning when a record is revoked or that check fails. Revocation preserves
protective position management. The offline worker test revokes a bound
record while a protected fixture position is open.

Autonomous research now picks one candidate using development data alone.
GENESIS uses a split within development data, and candidate selection compares
net return after modeled costs less maximum drawdown. The single frozen
candidate then goes through the existing independent holdout acceptance gate.
The regression changes only outer holdout bars and checks that the chosen
configuration stays fixed and that the original run writes one evidence record.
Development ranking and holdout validation use a single executable family
per candidate, matching the scope that a supervised grant can authorize.

### Cockpit frame pacing

Adaptive scene detail now judges sustained delays and spikes against the active frame
cap, including resource-throttled rates. Each detail change starts a fresh timing
window. Reduced motion avoids automatic detail changes while the cockpit is idle.
The resource governor uses UI-build p95 so intentional repaint intervals do not
trigger research throttling. The frame-cadence regression covers caps from 15 to
144 updates/s. Comparative native GPU and presentation timings remain open.

The WGPU cockpit now batches scene timing with the regular frame submission
and samples it at most four times per second. A failed timing read clears the
displayed GPU sample and allows a fresh measurement. Nearby viewport sizes
reuse offscreen targets within 32-pixel buckets. The HDR limits remain 2560
by 1440. The published v2.2.6 packages passed exact-tag CI and all four package
hashes matched the Evolution manifest. The standalone reported the expected
version. Comparative Windows frame pacing is still open.

The history worker now prepares telemetry fingerprints before handing snapshots to
the cockpit and resolves missing sources outside the render loop. Selecting a
different history source or network clears the previous source state. If a read
is in flight, its completion triggers a read of the latest selection. Frame
diagnostics include the longest UI build in the sample to expose brief stalls
that can disappear from the 95th percentile.

A visible cockpit now keeps its configured frame cadence when another
window takes keyboard focus, including during preview capture. Minimized
windows retain the low-rate repaint budget. Frame diagnostics sample
non-minimized windows so capture can be measured without stealing focus.

### Research qualification reporting

The engine worker owns recurring shadow research while a supervised grant is
active. A candidate that passes scientific checks is marked qualified in the
preparation workflow only if its trusted acceptance record was written. Shadow
runs report historical results without claiming trading authorization. Missing
required report metrics now surface as errors, and undefined profit factor is
shown as unavailable. The research result no longer makes claims about the
current state of an unrelated supervised session.

### Research result scope

Changing networks cancels outstanding cockpit strategy research. The UI
discards results from the previous network selection, including a switch
away and back to the same network. Before applying a newly researched
strategy, the cockpit recomputes the artifact digest and compares it with
the evaluated configuration. A changed or unreadable artifact leaves the
current strategy selection in place and asks the owner to rerun preparation.

### Boundary proposals for small accounts

A read-only wallet refresh with unchanged available capital preserves the
current session boundaries and owner approval. If the previous refresh could
not find a market that fits, Hydra tries again when fresh prices arrive.
Changed capital rebuilds the proposal and invalidates its prior approval.
The cockpit checks network, wallet and signer identity before using a
discovery snapshot. Activation and execution still check current balances
and exchange constraints independently.

### Unified Testnet preparation

Awaken Leviathan now starts Testnet research from the main preparation control
when a wallet is configured and no strategy is selected. Mainnet preparation
still starts whichever historical or paper checks are missing. If wallet
verification, authorization or risk acknowledgment changes during supervised
worker startup, the queued activation must pass the Treasury check again
before dispatch. Activating a financial session still requires owner approval.

### Testnet proof respects its approved budget

Both cockpit proof controls reject invalid budgets and pass valid values
without rounding them up to a larger dollar cap. The shared Testnet scenario
fits quantity to the entered budget including estimated entry fees at the
rounded venue price. If exchange minimums or lot size prevent a valid
entry within that budget, the scenario returns before submitting an order.
No live or Testnet exchange requests were used to verify this change.

A Testnet proof whose worker cannot start or loses its result channel now
clears the cockpit busy state and reports the failure. An interrupted proof
prompts the owner to inspect Testnet positions and protective orders before
retrying. Completion invalidates cached evidence so Treasury can recheck it,
while Testnet-specific notices stay in the Testnet cockpit.

### v2.2.7 release preparation

The Windows desktop all-targets suite passed 583 tests in an isolated
profile. The empty-Treasury adversarial test runs in a child process with
temporary data directories and leaves the workstation Treasury alone.
The release candidate includes the post-v2.2.6 cockpit, supervised activation,
research and Testnet proof fixes. Publication and independent package
verification are pending.

### Affordable Testnet proof market selection

Autonomous proof now checks marks and venue lot sizes on up to eight flat
Testnet markets before selecting one. It skips markets whose order minimum
already exceeds the budget. The actual proof sizes the order again at a new
mark using the same fee-inclusive precision rules before submission.

### Plain-language strategy decisions

Active supervised sessions now explain when the approved strategy produces
no entry candidate or when no market snapshot was available. FANG rejection
messages describe the specific scope, signal or budget condition in the
cockpit. The existing bounded decision feed suppresses identical consecutive
messages.

### Shadow research resumes after load interruptions

The supervised worker can retry a research cycle one minute after canceling
it for a slow engine tick. The retry waits for capacity, for the previous
job to exit, and for the same active grant and Watchdog supervision. A
canceled or replaced grant still clears that schedule.

### Cockpit engine status polling

Periodic engine status checks leave the IPC descriptor lookup on the
background IPC thread. The cockpit render thread queues the status query
and consumes its response without querying filesystem metadata on each
poll. Authenticated command handling remains in the same worker.

### Qualification freshness in the cockpit

The Treasury cache now discards an in-flight lookup when an evidence refresh
invalidates it. An expired cached record stops showing as verified at its
deadline, even before the background lookup completes. Mainnet preparation
also distinguishes waiting for evidence from an active public-paper run.

### Testnet proof has exclusive wallet ownership

The automated proof job acquires the supervised worker's Treasury-scoped
account lock before connecting and holds it through the residual exposure
check. The cockpit explains when a supervised worker must finish and shut
down before proof can use the same wallet.

The cockpit also shows when a Testnet proof is in progress and holds off
supervised activation on that network until the proof returns its result.
This avoids starting a worker that would compete for the proof's wallet lock.

### Scope-aware strategy and regime display

The cockpit reports the regime of the leading planned candidate. With no
candidate, it summarizes the eligible markets and distinguishes tied or
missing observations. An active grant displays its approved strategy while
waiting for a setup. A shadow-ranked or disabled strategy cannot appear as
the active strategy simply because the current cycle found no candidate.
This change affects reporting and leaves strategy selection and risk gates
in the existing engine path.

### Research artifact verification off the render thread

The research worker now loads and verifies the strategy artifact before
returning it to the cockpit. The UI applies the verified configuration only
when its originating network is current and the strategy scope is free.
The worker also verifies saved configurations during restoration. New
research results invalidate cached evidence and trigger a fresh lookup.

The isolated Testnet regression opens a disposable fixture wallet, holds its
worker ownership lock, and confirms the automated proof refuses to start
with a $19.88 budget before it can create scenario files or contact a venue.

### Release signing build is conditional

The publish job now installs Rust and builds the release-signing utility
only when a public verification key is configured. It still checks both
credentials together and rejects a partial configuration. The build step
receives no private key. Checksum-only releases keep the same package and
verification steps.

### v2.2.7 public package verification

All five jobs passed for the v2.2.7 tag. Independent public downloads matched
the Evolution manifest and published SHA-256 values for the standalone,
portable Windows package, Linux package and exact-tag source. The downloaded
Windows standalone reported version 2.2.7. No funded session was launched.

### Cockpit timing outliers

The Graphics panel now displays p99 and maximum UI update intervals from the
same bounded measurement window as p50 and p95. This exposes brief stalls
that p95 alone can miss. The regression injects three long updates among 100
samples and verifies that the measured tail and maximum remain visible.

### Settlement-specific learning risk

COGNITION uses risk attached to a particular settled round trip or its
verified entry order. A mutable symbol-level risk value cannot normalize
another trade. Partial fills of one entry order retain their shared risk
binding. Incomplete or mixed entry attribution leaves the trade out of
learning while settlement still records its realized PnL. Previously
persisted round-trip bindings remain readable.

### Post-release Windows regression

The isolated Windows desktop all-targets run passed 586 tests on
`8a29b8d`. This covers the post-release research worker, Testnet proof wallet
lock, frame timing diagnostics and settlement-specific COGNITION risk.
The run used temporary profiles and offline fixtures.

### Updater recovery from replacement failures

The Windows handoff verifies and restarts the original executable when
preflight fails after the cockpit exits. If a replacement fails and its
rollback copy is missing or damaged, it restores from the independently
verified backup. Both paths retain an error diagnostic. An isolated
PowerShell exercise checked original bytes and restart requests using
temporary files with process starts mocked.

### Updater failures show in Evolution

The update handoff writes a bounded, readable failure report before it
restarts the previous executable. Evolution reads the report at startup and
surfaces it in the update workspace. A new handoff clears the previous
report. A Windows PowerShell probe confirmed the failure was visible before
the mocked recovery launch.

### Update preparation stays responsive

Evolution verifies the staged package, writes the backup and prepares the
Windows handoff on a background thread. Before launching the restart it
rechecks maintenance readiness in the open Evolution workspace. A failed
worker or navigation away from Evolution cannot trigger a late restart.

The Evolution state tests cover navigating away and returning before
preparation completes, and a worker disconnect before it reports a result.
Both use isolated update directories and avoid starting any process.

### v2.2.8 release preparation

The v2.2.8 candidate packages the updater recovery, cockpit timing,
Testnet proof isolation, evidence freshness and settlement attribution
work. All 589 Windows desktop tests passed in an isolated profile.
Tag CI and independent verification of the published packages are pending.

### Wallet snapshot freshness is visible in preparation

The Prepare Leviathan panel shows when the wallet snapshot was verified.
The same panel can refresh collateral and market data without navigating
into Treasury. The refresh drives the existing boundary proposal logic and
shows progress while the read-only discovery runs.

Wallet discovery failures now stay visible in Prepare Leviathan, alongside
the retry control. Network changes and a new verification attempt clear the
previous error. A worker spawn failure is reported immediately.

Activation now waits for wallet discovery in progress. When discovery
finishes, updated collateral feeds the boundary proposal before the cockpit
checks queued activation. Failed discovery leaves activation blocked and
points back to the existing retry control.

Evolution now samples its cross-network engine descriptor status at most
once every two seconds while open. It forces a fresh check before handing
off an update and blocks the handoff if an engine descriptor is present or
its state cannot be read. The regression verifies both the cached and
forced probe paths.

### Testnet close requires independent fill read-back

Functional proof now checks the exact close quantity against exchange
fill records after protective-order cleanup and the zero-position check.
The close receipt alone cannot mark the proof verified. Matching uses the
venue order ID when available, and duplicate, wrong-side and unrelated
fills do not contribute to the confirmed quantity.

The proof now verifies entry and close quantities from the same final
exchange fill read-back. Both sides must match the expected quantity
without counting duplicates. Fill read-back follows position and
protective-order cleanup so missing proof does not delay those actions.

### Testnet artifact quantity verification

Testnet proof artifacts now retain the expected quantity and the observed
entry and close quantities. TrustStore requires all three to match, along
with successful execution and protective-stop replacement. The offline
fixture exercises mismatched quantities and an unsuccessful stop replacement
even when the other flags claim success.

### v2.2.8 public package verification

All five jobs passed for v2.2.8. Independent downloads matched the
published SHA-256 checksums and Evolution manifest for the standalone,
portable Windows package, Linux package and source ZIP. The verified
Windows executable reported version 2.2.8. The installed cockpit was not
opened during verification.

### Published update discovery and staging

Evolution's normal release discovery selected v2.2.8 from a v2.2.7 baseline.
It staged the official Windows standalone in a temporary update directory,
matched the independently verified SHA-256, and classified it as eligible
for the owner-approved checksum-only fallback. Signed automatic installation
remained unavailable. The verification did not apply the update or open the
cockpit.

A Windows handoff probe exercised the successful replacement path using
independently verified v2.2.6 and v2.2.8 release binaries in a temporary
directory. The installed slot matched v2.2.8, the rollback slot matched
v2.2.6, and the script requested exactly one mocked restart. No installed
application or user data was touched.

The startup-failure handoff was also exercised with verified release
binaries and mocked launches. When the replacement's rollback copy was
deliberately damaged, the script restored v2.2.6 from the verified backup,
retained the rejected v2.2.8 binary, and wrote a recovery diagnostic.

### Post-v2.2.8 Windows regression

All 592 Windows desktop all-targets tests passed on `1c1fabe` in an
isolated profile. The run covers the current Testnet quantity and
protective-order evidence gates, the wallet-refresh activation sequence,
and the Evolution handoff state tests. It does not provide funded
activation, exchange-backed Testnet execution or native frame pacing data.

### Activation holds on the control panel

Awaken Leviathan now shows its current activation blocker in the cockpit
even when preparation is available. Worker recovery and configuration
mismatch messages already have their own visible locations, so the panel
does not repeat them.

### Supervised research market scope

The worker now runs shadow research only on configured markets that match
the active grant. If no configured market matches, it reports that reason
instead of invoking the research service's default market list. This
keeps active-session research relevant to the approved session.

A shadow research result is only sent to the worker's decision feed while
its original grant is active, Watchdog supervision is present, and the job
has not been canceled. Failed thread starts are reported in that feed.

### Public-paper evidence verifies fresh market marks

A stopped public-paper service must have three committed observation cycles
with distinct fresh exchange marks before it can attest lifecycle evidence.
The check ignores repeated, stale and fixture-provenance rows and writes the
verified cycle count into the resulting artifact. A service that merely
increments its cycle counter cannot satisfy the TrustStore gate.

A bounded run of the public-paper producer on `20a8edd` used Hyperliquid's
public feed from a temporary profile. It stopped cleanly after 11 committed
cycles with zero reconnects. The artifact recorded three verified mark
cycles, passed the database integrity check and was accepted by the
isolated TrustStore. No credentials or exchange orders were used.

### Public historical research verification

On `6741447`, the autonomous BTC and ETH research path processed 721
aligned public bars and recorded a candidate with 16 simulated trades.
The historical verdict was QUALIFIED_FOR_PILOT and its configuration digest
matched the record accepted by the temporary TrustStore. This verifies the
historical prerequisite in isolation. No wallet, exchange orders or funded
activation were involved, and the temporary evidence was not deployed.

### Supervised activation regression after qualification changes

On `5d4e593`, all ten Windows integration tests in
`true_awakening_e2e` and `sovereign_autonomy_e2e` passed in an isolated
profile. The fixture paths cover supervised activation, consent and
Watchdog denials, controlled close, settlement-driven learning, and
Testnet lifecycle and wallet ownership. These results are from controlled
transports and do not certify exchange execution or funded activation.

### Published Windows cockpit startup

The checksum-verified v2.2.8 standalone initialized a dormant SQLite
history in a new Windows profile. SQLite quick_check returned ok. With
WGPU requested and reduced motion enabled, Windows reported a responsive
HYDRA — PROJECT LEVIATHAN window. The smoke test closed its own process
after observing startup. Interactive controls and frame pacing under load
were outside this check.

### Background cockpit rendering budget

The initial 15 Hz background budget applied to both unfocused and minimized
windows. Commit `dee0943` preserves the configured cadence until the window
is minimized, including when a preview tool takes keyboard focus. Input
and completed workers can still request immediate repaints.

Clean Windows profiles running the dev-profile WGPU cockpit at a 60 Hz
target produced three 120-update startup samples on the RTX 4070 Laptop
GPU. Overview had a 17.56 ms 95th-percentile update interval and a 55.12 ms
maximum. Two Treasury launches had 17.55–17.70 ms 95th-percentile intervals
and 70.58–176.44 ms maxima. The longest measured UI build was 3.94 ms.
These samples measure native UI update intervals. Encoded preview frame
delivery and the cause of the remaining gaps are still open.

### WGPU render targets during layout animation

The cockpit retains its current scene targets when the canvas shrinks by one
32-pixel allocation bucket. This prevents repeated HDR, depth, bloom, and shadow
resource creation when a layout oscillates around a bucket boundary. Larger
shrinks and shadow resolution changes still rebuild the targets. The regression
covers the allocation decision. Native frame timings during capture remain open.

### Optimized Windows cockpit launch routes

The WGPU release-profile binary built from `cbd5184` started a responsive
native Windows window in four fresh profiles. The launch arguments selected
spatial Overview with animation enabled, plus Treasury, Evolution and ORACLE
with reduced motion. Each process was started with a hidden-window request
and cleaned up after startup. This verifies the launcher accepts the routes
and reaches a responsive window. Interactive navigation, rendered content
and comparative frame times during capture remain open.

### Engine decision visibility and idle planning cost

The control center explains common entry holds in plain English and keeps
the original reason in a tooltip. When the entry gate reports no hold, the
panel shows the latest engine decision already available over authenticated
IPC. Cross-market correlation work now runs only when an entry candidate
reaches risk evaluation with another symbol in the portfolio. The result
is shared across candidates in the same tick, and missing correlations
retain their conservative fallback.

### Independent qualification refresh

After Awaken Leviathan starts preparation, historical research and Mainnet
public-paper evidence maintain separate refresh deadlines. A running
research job no longer postpones a due paper check. If TrustStore readiness
is still loading, the paper scheduler rechecks in five seconds instead of
waiting another full preparation interval. Network changes, suspension and
manual shutdown still clear the schedule. This job collects public-market
simulation evidence and does not submit exchange orders.

### Refresh after Mainnet strategy changes

When armed Mainnet preparation selects or restores a different strategy
digest, the cockpit immediately queues a public-paper readiness check for
the new digest. If a paper job is already collecting observations, Hydra
waits for it to finish before checking the new digest. An unchanged digest
keeps the existing schedule, and stopped preparation stays stopped.

### Portable Windows archive verification

The release workflow extracts the assembled Windows ZIP and compares every
staged file against its extracted copy. It also verifies that the primary
executable in the ZIP matches the standalone download before it generates
public checksums. On Windows, the workflow block accepted a package made
with the verified v2.2.8 executable and rejected a fixture whose portable
executable differed from its standalone copy. No release was published by
these checks.

### Small-wallet market eligibility messages

When no ranked market fits the suggested order ceiling, Treasury reports
the lowest estimated cost after lot rounding and entry fees. When ranked
lot or price data is unavailable, it directs the owner to refresh market
discovery. The $19.88 regression covers both cases alongside the existing
fee-inclusive ETH sizing check. These are controlled market fixtures.

### Small-wallet holds in the activation panel

The preparation panel now keeps the most recent Treasury proposal hold
next to the wallet collateral and market count. Research completion and
engine status messages no longer displace this explanation. A successful
proposal or network change clears the stored hold.

### Wallet and market discovery during preparation

Recurring cockpit preparation now also refreshes wallet collateral and
ranked market observations on the selected network. The refresh uses the
existing read-only discovery worker and runs only when no session scope
is approved, starting or loaded into a supervised worker. A failed market
proposal can then be reconsidered against the new discovery snapshot.

### Ranked market changes reach the next draft session

When wallet discovery finishes, Hydra can refresh its untouched draft
even if available collateral is identical to the previous snapshot. The
comparison uses the last applied session limits to preserve owner edits.
An approved, starting or loaded session is excluded from automatic draft
replacement. The explicit suggestion control can still request a new
draft. The cockpit evaluates new proposals on discovery completion.

### Discovery handoff to recurring research

For a dormant wallet whose session is still being prepared, the scheduled
research check waits for the wallet and market refresh. The cockpit applies
the new discovery result to the draft before research takes its market
list. A failed discovery defers that research check to the next interval.
Public-paper readiness keeps its independent schedule.

### Initial preparation waits for market discovery

If Awaken Leviathan starts wallet verification and research together, the
first research job now waits for discovery to finish. It can still restore
a saved qualified Mainnet strategy. The same wait applies to recurring
research, and a failed wallet refresh defers the job to the next interval.

The research handoff regression checks both initial and recurring
preparation paths. It covers waiting for verification, deferring after
failure, and retaining saved-strategy recovery for initial preparation.
It exercises the scheduling decision without a live wallet.

### Windows verification after preparation scheduling changes

All 597 desktop all-targets tests passed on `7fa6a59` in an isolated
Windows profile. A second isolated profile launched a responsive spatial
WGPU cockpit with reduced motion. The launch check used the local debug
build and requested a hidden window. It does not verify interactive
controls, frame times, or a funded session.

### Interactive Windows workspace verification

In the isolated `7fa6a59` debug build, the WGPU classic cockpit rendered
the dormant Overview and opened Treasury and Evolution from the visible
workspace bar. Treasury showed its unconfigured Testnet wallet route.
Evolution showed the installed version, maintenance gate and signing
status. The Alt+T attempt did not visibly change workspaces during this
run. No wallet was connected and no trading or update action was taken.

The built-in UI diagnostics showed estimates above 400 UI updates per
second in reduced-motion Overview and Treasury. This is a UI cadence
observation, not a GPU presentation measurement. The unusually frequent
repaints remain open for investigation.

### Cockpit repaint timer and cadence reporting

A temporary Windows trace showed the animated cockpit building about
144 UI frames per second with a 60 Hz target. Egui was subtracting its
predicted frame interval from Hydra's repaint delay. Hydra now includes
the prediction in its timer request so egui leaves the intended delay.
Immediate requests from user input and completed workers still work.

The UI rate now counts updates across elapsed sample time. A regression
covers short redraw bursts separated by an idle gap, which previously
could display a misleading rate above 400 updates per second. Frame-gap
percentiles and GPU pass timings remain available separately.

### Frame-rate-independent cockpit drawer motion

The classic cockpit drawer now advances its animation once per frame
using elapsed time. Opening and resizing no longer run at different
speeds solely because the display redraws at a different cadence.
Reduced motion still snaps directly to the target height. The regression
checks equal travel over one 60 Hz frame or two 120 Hz frames.

### Native Windows frame sample after the pacing fix

Setting HYDRA_LOG_FRAME_SAMPLE records one focused-window sample after
120 UI update intervals. The summary is written off the UI thread to the
cockpit startup log. An isolated WGPU Vulkan run on an RTX 4070 Laptop GPU
at a 60 Hz target recorded 17.09 ms median, 17.51 ms p95, 17.73 ms p99
and 17.79 ms maximum UI update gaps. Median UI build time was 0.41 ms.
Elapsed sample throughput was 68.52 updates per second, including short
wakes. This is a short native cockpit measurement, not displayed-frame
timing or a capture-under-load benchmark.

### Windows comparison across cockpit frame targets

The same native WGPU Vulkan debug build on the RTX 4070 Laptop GPU
recorded three independent 120-update samples in temporary profiles.
The windows used classic mode with animation enabled.

| Target | Median gap | p95 gap | p99 gap | Maximum gap |
| --- | ---: | ---: | ---: | ---: |
| 30 Hz | 33.80 ms | 34.13 ms | 34.38 ms | 34.46 ms |
| 60 Hz | 17.04 ms | 17.43 ms | 17.59 ms | 17.62 ms |
| 120 Hz | 8.74 ms | 9.11 ms | 9.16 ms | 9.33 ms |

These samples measure UI build cadence under short, idle conditions.
They leave compositor presentation, sustained capture, and loaded scene
measurements open.

### Frame pacing across workspace launch routes

At a 60 Hz target, Treasury, ORACLE, and Spatial recorded median UI gaps of
17.05, 17.05, and 17.04 ms. Their largest gaps in the 120-update windows
were 17.61, 17.98, and 17.78 ms respectively.

Evolution's initial 120-update samples included extra short redraws.
Three runs measured median gaps near 7.2 ms and p99 gaps between 17.37
and 17.51 ms. A temporary repaint trace attributed the early requests
to egui scroll-area animation. Once the initial animation settled, the
trace showed paced updates around 17 ms apart, with occasional immediate
worker wake-ups. These checks used native launch routes and did not
measure click-driven transitions or displayed frames during capture.

### Keyboard-accessible Treasury mode controls

Treasury mode cards now use native egui buttons with wrapping labels.
The controls participate in keyboard focus and use the same existing
mode, suspension and supervised-activation handlers.

A widget regression gives the same activation button keyboard focus and
sends Enter through egui. It checks that the button emits a click without
opening a native window or touching Treasury credentials.

### Current Windows activation and settlement regression

All 12 tests in awakening_acceptance, sovereign_autonomy_e2e and
true_awakening_e2e passed on d9a0e6b in a temporary Windows profile.
The run exercised supervised activation and scope refusal, protective
execution and settlement, COGNITION learning, controlled close, and
Watchdog restart-budget exhaustion. It used controlled exchange
transports and did not connect a funded wallet or certify exchange
execution.

### Spatial activation navigation

Rendering a floating workspace now preserves a different workspace
selected by its controls. Opening Activation Workflow from the Treasury
panel keeps Overview selected after the Treasury panel finishes drawing.

Spatial panels now receive their rendered workspace explicitly. Drawing
a pinned panel no longer changes the cockpit's selected workspace, and
navigation from a subsystem body uses the common workspace handler.

### Evolution approval follows its visible workspace

In Spatial mode, Evolution retains a pending install preparation only
while its panel is open and expanded. This also covers a pinned panel
when another workspace is selected. Closing or collapsing the panel
revokes the pending approval. Classic mode still follows the active tab.

The spatial visibility regression covers a pinned Evolution panel across
workspace selection, collapse, reopen, and close. It exercises the same
visibility predicate used by approval handling without installing anything.

Spatial panel bodies now recheck their open and expanded state after
header controls run. An Evolution handoff cannot start from a panel
that the owner closed or collapsed earlier in the same UI frame.

### Supervised research ownership

Once a supervised session is active, the cockpit cancels any remaining
preparation research and disables starting a second cockpit research job.
The supervised worker continues shadow research through its approved
market scope.

During an active supervised session, preparation displays worker research
ownership and the latest worker research message from authenticated IPC.
The dormant cockpit countdown no longer appears as the active schedule.

If the supervised worker interrupts a research job after an engine tick
uses its time budget, it reports the reason through authenticated IPC.
The cockpit can show why research paused while the engine prioritizes
position management. The worker emits the message once per interruption.

When a new supervised shadow cycle begins, the worker reports its
approved market count. This supersedes any previous pause message in
the cockpit. Spawn failures and completed evaluations remain separate
worker decisions.

### Testnet proof retains protection until flatness is confirmed

Before canceling protective stops, the proof now reads the venue's open
positions independently of the close receipt. If exposure remains or
the read fails, the proof fails and retains protection. The controlled
transport regression returns a successful close receipt while leaving
the position open and verifies that the remaining stop stays in place.

### Testnet proof refuses pre-existing protection

A flat symbol with a pre-existing protective stop is no longer accepted
as a fresh proof baseline. This prevents a retry from inheriting or
canceling protection from an earlier run. A controlled acceptance case
verifies refusal before another fill and checks that the stop remains.

Automated Testnet market selection now skips symbols with existing
protective stops before requesting prices. The proof still independently
checks its selected symbol before placing an order.

### Resting-order checks for Testnet proof

Automated selection skips symbols with resting orders. The proof checks
the venue order list again before entry and before accepting cleanup.
This covers pending entries as well as the separate protective-stop
checks.

A controlled acceptance case now presents a flat Testnet symbol with a
resting entry. It checks that the proof refuses to start, the fill count
does not change, and the existing order remains intact.

### Resting-order verification in trusted Testnet evidence

Testnet reports now record a separate zero-residual-orders check.
TrustStore requires that affirmative check before accepting proof.
Older reports still deserialize for review, with the missing check
defaulting to false. The fixture verifies that matching fills alone
cannot compensate for the missing check.

Both cockpit Testnet proof routes and the task list now report the
flat-position and no-resting-orders results separately.

A controlled acceptance case now leaves a resting order immediately
after the proof closes its position. It verifies that Hydra refuses
qualification even though the position is flat.

### Published v2.2.5 artifacts reverified

All four public packages under the v2.2.5 tag matched the release
manifest and SHA-256 checksum file. The manifest identified the tagged
commit. The Windows portable ZIP passed its CRC check, contained the
same executable as the standalone download, and preserved the tagged
README and memorial rule. These checks downloaded the published bytes
without running the package.

### Optimized Windows cockpit verification on e59d4c7

The release-profile WGPU cockpit built successfully. Its local executable
SHA-256 was b9750668c79d66a9fad6542bba8dc21826fc90bdde55387f15864e289be3e083.
Spatial Overview and classic Treasury both launched responsive windows
in isolated profiles. At a 60 Hz target, each 120-update sample had a
median UI gap of about 17 ms and a maximum of 17.52 ms or less.
These are local UI timing samples. No release was produced by this build.

### Standalone public-paper worker and session provenance

The optimized Windows cockpit from e59d4c7 ran its embedded public-paper
worker in an isolated profile. It committed six paper cycles in seven
bounded ticks, stopped cleanly, and passed SQLite quick_check.

The smoke also exposed that the public-feed worker accepted offline
demo sessions. The worker now rejects demo and replay kinds before
starting the feed or changing session status. A regression covers both
kinds. Public-paper cycles remain simulation-only.

On Windows, the executable built from 883eb1f refused both offline demo
and historical replay worker invocations with exit code 1 and the
session-kind explanation. Both stored session records were unchanged.
The process test used temporary profiles and loopback endpoint arguments.

### Public-paper confirmation follows the completed session

After automated public-paper preparation stops, the cockpit checks
TrustStore for a valid record tied to that exact session fingerprint.
An older valid record can still satisfy general readiness, but it
cannot make a new run appear to have qualified. The trust regression
checks that a valid bundle cannot satisfy another fingerprint.

### Paper qualification smoke and Watchdog CI follow-up

The Windows executable built from 3059e24 ran two public-paper sessions
in one isolated profile. The longer run committed 11 cycles and recorded
three verified fresh mark cycles. The single-tick run created no cycles
and no evidence bundle, while the earlier bundle remained tied to its
original session. SQLite quick_check returned ok.

GitHub Windows run 47415252863 timed out while waiting for a replacement
worker in the Watchdog restart-budget test. The fixture now allows
additional startup and heartbeat time and checks the OS termination
command result directly. Production Watchdog timings remain unchanged.

### Watchdog restart after a graceful recovery stop

The Watchdog now applies its normal restart budget when an unhealthy
worker exits with code zero during a Watchdog-initiated recovery stop.
A worker that exits cleanly without a recovery request still ends
supervision. The regression exercises clean shutdown in the recovery
window without an exchange connection.

The Windows restart-budget integration test now checks that each
replacement reports OBSERVATION with no active grant. A renewal request
using a prior session identifier is refused through authenticated IPC.

### Startup approval is cleared when the observed worker changes

Pending activation now remembers the first healthy supervised worker it
observes. If a later status response identifies a different worker
before activation is submitted, the cockpit clears the pending approval
and asks the owner to review the session again.

The cockpit now carries the reviewed worker PID through its IPC queue
for activation. The sender checks the descriptor PID before connecting
and refuses a changed destination. A loopback regression verifies the
refusal happens before a request consumes its nonce.

### Combined Windows verification after worker binding

On ad31e61, all 366 desktop library tests and 12 lifecycle and acceptance
tests passed in an isolated Windows profile. The run covers IPC
destination binding, restart-budget exhaustion, stale lease refusal,
authorization denials, protection, and settlement in controlled
transports. It does not provide funded GUI or exchange evidence.

### Release workflow checks the packaged paper worker

The Windows release job now invokes the staged standalone executable
against an isolated offline demo. Packaging requires a session-kind
refusal and an identical session record afterward. The exact workflow
step passed locally with debug binaries. A tagged run will exercise
the same step with release binaries.

The same standalone worker smoke script now runs on main and pull
requests against the optimized Windows cockpit. The tagged release
workflow reuses it against the staged package. A local run verified the
extracted script against Windows debug executables.

### Windows CI preserves the verified standalone executable

Once the main-branch Windows desktop job passes its worker check, it
stages the optimized cockpit executable and a SHA-256 checksum as a
seven-day Actions artifact. A local run of the staging block confirmed
that the staged copy and checksum match the optimized input binary.
This makes exact-commit runtime verification possible before tagging.

### v2.2.9 maintenance release candidate

The Windows candidate passed 605 desktop offline tests and opened a
responsive WGPU cockpit in a clean profile. Versioned publication
requires the exact-tag verification and packaging workflow. The native
startup sample and remaining capture gaps are in TEST_RESULTS.md.

### Testnet preparation resumes after wallet setup

Awaken now keeps the initial Testnet research request pending when it
opens Treasury for a missing wallet. After Treasury verifies the new
wallet and discovers markets, research can start on the next cockpit
update. Discovery still in progress or missing evidence keeps the
request waiting. Failed discovery defers the research cycle.

When wallet discovery cannot start, Awaken routes the failure through the
same preparation scheduler. A missing discovery worker no longer lets a
configured wallet start research using an unverified market scope.

### Published v2.2.9 package verification

Exact-tag run 47426403248 passed all five jobs and published v2.2.9.
The standalone SHA-256 is
`77f9a44204f21e3091f3afefdb85e8ffcd0e855c2b36bc0db9f8c6cfc09be99c`.
All four public packages matched the release manifest. The published
standalone started cleanly on Windows with a new dormant profile.
TEST_RESULTS.md records the native startup sample and its limits.

### Awaken preparation uses the resource-aware scheduler

Awaken queues its first historical research and public-paper checks in
the same scheduler as recurring preparation. The first jobs now wait
when host load calls for a research pause. Public historical preparation
can still run before a Mainnet wallet is set up. Configured wallets
wait for discovery, and public-paper preparation rechecks evidence
before starting a new run.

### Research holds when a wallet has no selected market

When the configured wallet has no selected market, the cockpit holds
wallet-scoped research and explains the missing scope. The public
historical defaults remain available before a wallet is configured.

### Fast graphics fallback for sustained stalls

Adaptive graphics now drops directly to Low when at least 16 samples
show sustained severe cadence loss relative to the configured target.
The 9 FPS regression exercises the early fallback and checks that
the same sample does not trigger it at an intentional 15 Hz target.
The cause of the reported slowdown in the owner’s Windows session
and sustained native performance after the change remain unverified.

### Ascendant Leviathan wallet-to-execution priority

The approximately $20 wallet is a representative test case. Operational
acceptance still requires the Windows activation walkthrough and an
authorized, exchange-backed Testnet lifecycle with position, protection,
closure and settlement read-back. No credentials or exchange mutations
were used in this development check.

ORACLE now applies each instrument’s recorded minimum in historical
replay and checks the simulated entry cost including fees. Older
datasets without an instrument specification retain the $10 model
default. The regression raises both markets’ minimums above starting
equity and requires the otherwise trading replay to produce no trades.

### Wallet capital drives the research execution model

Cockpit research for a configured wallet starts with positively verified
available capital. GENESIS development ranking and ORACLE holdout and
walk-forward use the same execution model, recorded with the acceptance
report. A wallet-scoped run performs this evaluation even when a prior
public strategy artifact is available. Public research without a wallet
keeps its default simulation balance. The $19.88 regression checks that
a below-minimum candidate produces no simulated holdout trade.

The earlier frame-fallback build sampled 120 native WGPU startup
updates at a 60 Hz target. It averaged 56.23 updates per second with
an 18.03 ms 95th-percentile interval and one 218.96 ms maximum.
This confirms the startup sample reached a responsive cadence. It
does not verify sustained preview delivery or the owner’s session.

### Research results stay within the initiating wallet scope

Cockpit research records the wallet, signer and available collateral
used at launch. At completion, the cockpit compares them with current
verified Treasury state. It discards a result for a changed scope and
reschedules research when automatic preparation is enabled. Public
research cannot fill the strategy slot after a wallet is configured.

### Testnet proof verifies replacement before canceling protection

The proof now confirms the replacement reduce-only stop on the venue
with the expected side and sufficient quantity before removing the
original. The controlled transport acknowledges a replacement without
showing it in read-back. The proof fails and leaves the original stop
and its position in place.

### The supervised engine verifies stop replacement before cancellation

Engine recovery now requires independent venue read-back of a distinct,
reduce-only replacement on the expected side with enough quantity.
A missing replacement or read-back error keeps the old stop and holds
new entries. A controlled engine acceptance case forces an acknowledged
replacement to be absent from the venue list and checks both results.

### Recovery retains a verified stop when both orders are visible

Protection reconciliation now searches all visible stops for a matching
reduce-only order before cleaning up extras. An out-of-date first row
can no longer cause Hydra to cancel a matching replacement. When no
visible stop matches, reconciliation preserves extras and holds entries
while the replacement is verified. The regression places the valid
replacement second in venue order.

### Stop recovery compares the actual submitted trigger

Hyperliquid stop placement and engine recovery use the same directional
trigger normalization. Recovery compares it to the venue read-back so a
valid rounded trigger does not look like an outdated order. Replacement
read-back also checks the trigger before original protection can be
canceled. The regression covers both directions and repeat normalization.

### Recovery reports incomplete protective stop read-back

A required venue read failure before reconciliation prevents mutations
from a partial snapshot. A required read failure after a mutation now
marks protection unverified in the engine report and authenticated state,
as well as holding new entries. Controlled acceptance covers failed
read-back after an orphan stop is removed from a flat position.

### Hyperliquid protection requires a classified stop-loss order

The adapter now recognizes reduce-only Stop Market and Stop Limit
orders as protection only when the venue marks them as active triggers
and supplies a usable side, quantity and trigger price. Take-profit
and ordinary reduce-only orders stay outside stop-loss recovery and
cleanup. Wire-format cases cover accepted stops and rejected order types.

[Hyperliquid frontend open orders](https://hyperliquid.gitbook.io/Hyperliquid-docs/for-developers/api/info-endpoint)
and [order types](https://hyperliquid.gitbook.io/hyperliquid-docs/trading/order-types)
define the fields used in this classification.

### Reviewed activation waits for startup recovery

Awaken keeps reviewed consent through transient recovery and protection
holds until the existing startup deadline. It discards the request for
an emergency or breaker hold, an already-active worker, an observation-only
worker or a replaced worker. The approved network, limits, strategy and
risk digests are still checked before dispatch.

### Activation approval binds the verified wallet and collateral

The cockpit records the verified wallet, signer and available collateral
alongside the agreed limits and strategy and risk digests. A review made
before an account change cannot start a session on an already connected
worker or after queued startup. The cockpit requests a fresh review.

### Testnet proof reports settlement independently of functional success

After fill and cleanup verification, the proof submits its matched
fills and scoped venue funding history to the shared settlement engine.
The artifact and cockpit report verified net USDC only when the full
proof quantity settles. Missing fees, funding coverage or an unverified
PnL convention leave a separate settlement hold. The existing functional
proof gate retains its fill, protection and cleanup meaning. v3.0.0 still
requires exchange-backed financial settlement evidence.

### Settlement corroborates exchange-reported PnL per fill

An unverified exchange PnL convention no longer holds a fully matched
exit when its reported PnL exactly matches one of the independent
price-derived values, before or after the known exit fee. This comparison
does not assign a global venue convention. Partial attribution, missing
fees, ambiguous values or disagreements retain the existing holds.
Verified net PnL still subtracts attributed entry and exit fees and
includes only covered funding.

### Trusted Testnet settlement claims require the full closed quantity

The proof now stores the settled quantity next to verified net USDC.
TrustStore rejects a settlement claim without the full expected quantity,
without a usable net amount, or with a simultaneous settlement hold.
Functional proof artifacts that make no settlement claim retain their
existing meaning. The regression covers missing, partial and conflicting
settlement evidence.

### Readiness distinguishes functional Testnet proof from settlement

TrustStore now summarizes the financial outcome from the selected
authenticated Testnet artifact. Existing readiness surfaces display
either its verified net USDC or that financial settlement remains
unverified. The distinction survives cockpit restart. Functional
evidence eligibility is unchanged.

### Testnet verification remains accessible when settlement is held

The Mainnet preparation screen keeps its existing Testnet proof shortcut
available until an authenticated proof includes full verified settlement.
Expired evidence clears the displayed settlement amount. The functional
qualification and owner approval gates remain in place.

### Testnet qualification retries delayed evidence without trading again

After the position and orders are cleared, qualification re-reads lagging
fill evidence within a bounded retry window. It retries a failed funding
read once. Retries never resubmit entry, protection or closure. The
controlled case hides the first close read and verifies that the proof
settles with exactly the original two fills.

### Testnet proof trades stay bound to the reviewed wallet

The cockpit identifies the verified wallet and signer when the owner
starts a proof trade. The worker checks them against Treasury before
opening the signer and against the constructed adapter before any
submission. The existing control now identifies itself as a Testnet
trade. The wallet ownership lock, proof budget and Testnet isolation
still apply.

The wallet replacement regression selects a different account before the
proof task starts. It checks that the task rejects the change before
creating a work directory or connecting to the venue.

### FANG planning holds entries when exposure cannot be valued

The engine now gives the planner zero remaining entry budget when any
open position lacks a usable mark or has invalid notional. Unknown
exposure can no longer appear as free capacity in the candidate planner.
The execution-time account and market evidence checks still apply.

### Antigravity handoff

The v2.2.10-rc.1 release notes record the implementation boundary at
`a5ff737`, the verification performed and the remaining prerequisites
for full v2.2.10 and v3.0.0. Follow the exact tagged workflow for
publication and asset evidence.
