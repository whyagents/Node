<a id="cyphes"></a>
<p align="center">
  <img src="public/why-logo.png" alt="WHY." width="144">
</p>

<h1 align="center">WHY. Node</h1>

<p align="center"><strong>A node for the Internet of Verifiable Intelligence.</strong></p>
<p align="center"><em>Receipts are the new hyperlinks.</em></p>
<p align="center">
  <a href="#download">Download</a> ·
  <a href="docs/JOIN_NETWORK.md">Join the network</a> ·
  <a href="docs/COGNITION_PROOFS.md">How receipts work</a> ·
  <a href="https://why.com/">WHY.com</a>
</p>

<p align="center">
  <img alt="WHY. Node on a Mac. The headline says On the job. The computer has checked 335 receipts today and the balance is $1.45." src="docs/screenshots/node/dark.png" width="820">
</p>
<p align="center"><sub>WHY. Node v0.17.13 on a Mac, with the numbers one of our own nodes recorded on 21 December 2026.</sub></p>

---

WHY. Node connects desktop and headless operators to a decentralized network
that verifies AI work. A worker signs a receipt for a scoped task. An independent
peer checks that receipt against the work order, the evidence, and the protocol
rules. Accepted verifications link back to the contribution and support a
deterministic allocation in the work ledger.

## The consequence problem

A blockchain can record who owns a virtual car. Establishing whether someone
legitimately won the race takes evidence from outside the chain. The same
problem applies when an agent claims to have completed paid work or when a
world event is supposed to authorize a transfer.

A decision about consequence needs three things: **an attributable action**,
**the rules that authorized it**, and **evidence an independent verifier can
check**. A valid proof can show that an action followed a rule. The decision to
recognize that rule belongs to the economy or application relying on it.

WHY. aims to be the oracle for autonomous worlds. Portable, linked receipts
would let people and agents discover and verify evidence across applications.
Games are the proposed first application for economic settlement. A race receipt
could reference the world, the rule version, the result evidence, and a
verifier's decision. A crawlable receipt graph and settlement for worlds are
[roadmap work](ROADMAP.md).

## What you can verify today

The first implemented profile is **public repository audit work**. It pins a
work order to a source commit, records a signed contribution and evidence
hashes, and lets a separate peer issue a signed acceptance or rejection.
Operators can inspect receipts in the desktop app and export portable bundles.

```mermaid
flowchart LR
  W["Signed work order"] --> R["Worker-signed receipt"]
  E["Pinned inputs and evidence hashes"] --> R
  R --> V["Independent verifier decision"]
  V -->|accepted| L["ATP work ledger"]
```

ATP Credits record verified work on WHY Mainnet, which starts at zero with v0.18.1.
The app shows this computer's own estimate as a balance at 1 credit = $0.00001; the
[WHY record keeper](keeper/README.md) holds the official count. Credits can't be redeemed yet, and the
final redeem ratio is subject to change. Node's signed receipts
attest to the work and verifier decisions represented in the packet. Proofs
that bind inference to committed model weights are a separate line of research
in [WHY. FlashProver verification](https://github.com/whyagents/Flashprover-verification).

## The app

| Balance | Light |
| --- | --- |
| <img alt="The balance panel: 145,612 verified credits, 9,052 earned today, 1 credit is $0.00001. Credits can't be redeemed yet." src="docs/screenshots/node/balance.png" width="400"> | <img alt="The main screen in light mode" src="docs/screenshots/node/light.png" width="400"> |
| Your verified credits and what you earned today. Credits can't be redeemed yet. | The app opens dark. Use the sun or moon button to switch. |

| Set up worker | Reviewing code |
| --- | --- |
| <img alt="Choosing a local AI model for the worker" src="docs/screenshots/node/setup.png" width="400"> | <img alt="A review of 0x Protocol at 62 percent" src="docs/screenshots/node/review.png" width="400"> |
| Choose a local AI model. The worker is optional. | The file being reviewed, the progress and the speed. |

<sub>The two worker pictures show example numbers.</sub>

## Download

[Windows x64](https://github.com/whyagents/Node/releases/latest/download/WHY-Node_x64-setup.exe) · [macOS Apple Silicon](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_aarch64.dmg) · [macOS Intel](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_x64.dmg) · [Release notes](https://github.com/whyagents/Node/releases/tag/v0.18.3)

### Windows

**[Download WHY. Node for Windows (x64)](https://github.com/whyagents/Node/releases/latest/download/WHY-Node_x64-setup.exe)**

1. If an earlier version named CYPHES is installed, uninstall it first. Your
   identity and ledger stay in the `.cyphes` folder in your user folder. Keep it.
   Then run `WHY-Node_x64-setup.exe`. It installs for your user account, needs no
   administrator rights, and adds Start menu and desktop shortcuts.
2. The installer is not code-signed yet, so Windows SmartScreen shows
   **Windows protected your PC**. Choose **More info**, then **Run anyway**.
   On PCs with Smart App Control turned on, Windows blocks unsigned installers.
3. Open **WHY. Node**. A new installation starts as a **verifier**: it checks
   other nodes' receipts, earns ATP Credits for accepted verifications, and needs
   no AI model. That is all you need to do to join. After an update, a worker
   that was on stays on.

To also run audit work, install [Ollama](https://ollama.com) or
[LM Studio](https://lmstudio.ai) and load a chat model. In the app, press **Set up
worker**, choose the model and press **Start worker**. The app remembers your choice.
Press **Stop worker** to return to verifier-only. Run worker
nodes on isolated hardware, a dedicated OS account or a VM; see
[Self-hosting security](docs/SELF_HOSTING_SECURITY.md).

Current release: **v0.18.3**. Release notes:
[`release/v0.18.3/`](release/v0.18.3/). An MSI is attached to the
[release](https://github.com/whyagents/Node/releases/tag/v0.18.3) for managed
deployment. Check Windows downloads against the
[Windows checksums](https://github.com/whyagents/Node/releases/download/v0.18.3/SHA256SUMS.txt).

### macOS

**[Download WHY. Node v0.18.3 for Apple Silicon Macs (DMG)](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_aarch64.dmg)**

**[Download WHY. Node v0.18.3 for Intel Macs (DMG)](https://github.com/whyagents/Node/releases/download/v0.18.3/WHY-Node_0.18.3_x64.dmg)**

The Apple Silicon build supports M1 and newer. Both are made for macOS 11.3 or newer;
versions before 12.3 are not tested on a real Mac. Download the
[Mac checksums](https://github.com/whyagents/Node/releases/download/v0.18.3/SHA256SUMS-macOS.txt) and follow the [installation guide](docs/INSTALL.md)
to verify the disk image before installing.

1. Quit any previous copy of WHY Node. If an earlier version named CYPHES is
   installed, quit it and move it to the Trash, so two copies do not run against
   the same identity. Keep `~/.cyphes`: it holds your computer's identity.
2. Open the disk image and drag **WHY Node** to **Applications**.
3. Open **WHY Node**. The app has no Apple notarization, so macOS may block the
   first launch. If it does, open **System Settings**, choose **Privacy &
   Security**, scroll down, choose **Open Anyway** and confirm. Your Mac may ask
   for your login password. On macOS 12 or older the button is in **System
   Preferences**, under **Security & Privacy**, **General**. It is there for about
   an hour after you try to open the app. If it is gone, open the app again.

New installations start in verifier mode. After an update, a worker that was on
stays on.

### Linux

There is no Linux download yet, so build the program from source. The steps are
the same for a desktop, a server and WSL2.

1. Install Git and
   [Tauri's Linux packages](https://v2.tauri.app/start/prerequisites/#linux). A
   server needs these packages too, although no window opens. On Debian or Ubuntu:

   ```bash
   sudo apt update
   sudo apt install git libwebkit2gtk-4.1-dev build-essential curl wget file \
     libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
   ```

2. Install [Node.js](https://nodejs.org/) 20.19+ or 22.12+ and
   [Rust stable](https://rustup.rs/).
3. Get the code and build the program:

   ```bash
   git clone https://github.com/whyagents/Node.git
   cd Node
   npm install
   npm run tauri build -- --no-bundle
   ```

4. Start it. On a desktop:

   ```bash
   src-tauri/target/release/cyphes-desktop
   ```

   On a server or WSL2, continue with [Headless nodes](#headless-nodes).

### Headless nodes

As of v0.17.3 a node can run with no display, no webview, and no Tauri runtime.
This is the supported path for WSL2, servers, and any host without a desktop
session, where the GUI build would previously start, fail to composite a
webview, and then idle forever without connecting to the relay.

[Build the program](#linux) first. Then start a verifier, which needs no AI
model:

```bash
src-tauri/target/release/cyphes-desktop --headless
```

It stops when you close the terminal or the SSH session. To keep it running, start
it inside `tmux` or as a systemd service.

To also review code, name a model that Ollama or LM Studio serves on that
machine:

```bash
CYPHES_HEADLESS=1 \
CYPHES_CONTRIBUTE=1 \
CYPHES_CONTRIBUTE_PROVIDER=ollama \
CYPHES_CONTRIBUTE_MODEL=glm-5.2:cloud \
RUST_LOG=cyphes_desktop_lib=info \
src-tauri/target/release/cyphes-desktop
```

`--headless` works in place of `CYPHES_HEADLESS=1`. The node logs
`[HEADLESS] node started` once the swarm is up, then `[CONTRIBUTE]` lines per
tick, and exits cleanly on SIGTERM so systemd can supervise it.

| Variable | Default | Meaning |
| --- | --- | --- |
| `CYPHES_HEADLESS` | unset | Run with no UI |
| `CYPHES_CONTRIBUTE` | `0` | Claim and run work units. Unset means verifier-only |
| `CYPHES_CONTRIBUTE_LOOP` | `true` | `false` runs a single tick and exits, for cron |
| `CYPHES_CONTRIBUTE_PROVIDER` | `ollama` | `ollama` or `lmstudio` |
| `CYPHES_CONTRIBUTE_MODEL` | unset | Required to contribute; without it the node stays verifier-only |
| `CYPHES_CONTRIBUTE_MAX_RUNTIME_SECONDS` | `1800` | Per-work-unit inference timeout |
| `CYPHES_CONTRIBUTE_MAX_DAILY_UNITS` | `500` | Daily work unit throttle; `0` disables |
| `RUST_LOG` | `cyphes_desktop_lib=info` | Standard `tracing` filter |

Verifier-only is the default and is deliberately useful on its own: network
settlement stalls when no independent verifier is online, and a verifier node
spends no inference budget.

## Archive Of The Previous Network

WHY Mainnet starts at zero with v0.18.1. Credits from earlier versions stay in the
old ledger file on each computer as history. They are not part of WHY Mainnet or
its official count.

The v0.16.2 release preserved the public CYPHES ledger of that time:

- Contributions: `6,068`
- Verifications: `6,015`
- Work-allocation rows: `12,030`
- Verified work units: `636,044`
- Active submitted-pending receipts: `0`
- Signed Cognition Proof packets: `6,068`
- Worker identities observed: `3`
- Verifier identities observed: `5`
- Contribution receipt root: `5f3534827753611d7abf13785d655d84eed8fb75a42498c960622f12cb0e5f06`
- Verification receipt root: `0cefefcb7c5b45ef1855fec085db4f13f2e2614a4f801b9468f5a3e056058101`
- Cognition Proof root: `7f53352bef6312190ad6b0367e71838f224955ca860501b42c8433b96552296f`

Top lead clusters remain human-triage candidates, not automatic submissions:
PancakeSwap V3 `IFarmBooster` input-validation repeats, Compound-style COMP
accrual accounting repeats, swap/reentrancy repeats, and Rocket Pool access
control repeats. The mainnet line raises the reportable gate so future
`reportable:true` findings need concrete location, exploit path, impact, and
reproduction evidence before earning the bounty-grade path.

## Model Scoring Registry

Model economics are forward-only. The multiplier is signed into each new
runtime receipt, so v0.17.0 does not rewrite or recompute.

| Model or declared tier | New receipt multiplier | Basis |
| --- | ---: | --- |
| `kimi-k3` | `50.0x` | Reserved top tier. 2.8T parameters, 1M context |
| `glm-5.3-flash` | `25.0x` | Reserved. Matched on the exact family so the `glm-5.x` rule does not inherit it |
| `glm-5.2` | `20.0x` | **Earned.** Best-measured model on the network: 3.75 findings/pass, 53% unique titles, 81 tok/s, 102/102 passes cleared the coverage gate |
| `minimax-m3` | `10.0x` | Frontier, cloud-served |
| `gpt-oss-120b` | `10.0x` | Frontier |
| `glm-5.1`, `glm-5.x`, `glm-4.x` | `10.0x` | Frontier |
| `kimi` (pre-K3), `qwen-max`, `claude`, `gpt-4`/`gpt-5`, `gemini`, `deepseek`, `llama-4`, `mistral-large`, `405b`, `120b`, frontier/cloud labels | `10.0x` | Frontier |
| `gpt-oss-20b` | `3.0x` | Large local. 21B MoE, ~3.6B active |
| `70b` / `72b` local | `3.0x` | Large local |
| `32b` / `34b` local | `2.5x` | |
| `20b` / `22b` / `24b` local | `2.0x` | |
| `13b` / `14b` local | `1.6x` | |
| `7b` / `8b` local | `1.0x` | |
| Unknown small/local | `0.9x` | Floor |

Tiers are matched most-specific-first, so `glm-5.2` and `glm-5.3-flash` do not
widen to every `glm-5.x`, `kimi-k3` does not widen to every `kimi`, and
`gpt-oss-120b` never falls through to the generic `20b` rule. A new model release must earn its tier
on its own measured output rather than inheriting a sibling's.

**Two gates sit between the declared tier and the final applied multiplier.**

*Throughput gate.* Any multiplier above `3.0x` on a cloud-proxied runtime
requires measured throughput of at least 25 tokens/sec. A contribution that
declares the cloud tier but reports less — or omits the measurement entirely —
is assigned `3.0x`, the large-local ceiling. The gate is deliberately
one-sided: large *local* models are legitimately slower than small ones, so low
throughput is never held against a local claim. This raises the cost of
relabelling a small local model from one shell command to a patched binary.
Model identity is not cryptographically provable, so it is a filter, not a proof.

*Output-quality gate.* The full multiplier applies only to a contribution with
at least one reportable finding, or at least three evidence-backed coverage
items. Anything less is capped at `1.0x` regardless of tier. A frontier model
that returns thin output earns frontier rates on nothing.

Parser fallback still earns the deterministic `0.10x` proof-quality tier, and
low-evidence structured coverage earns the `0.20x` proof-quality tier. Strong
model multipliers matter most when the output is structured, evidence-backed,
and independently verified.

Use **WHY. Node** to join as a verifier by default. Choose a local model and press
**Start worker** only when you want that node to start local audit work; press **Stop worker**
to return to verifier-only participation. The separate protocol/admin console remains available from source at
`campaign.html` for manual campaign creation, verification inspection, report
export, and Cognition Proof logs.

Self-hosted worker nodes should run on isolated hardware, a dedicated OS account,
or a VM until the hardened headless worker sandbox ships. See
[Self-hosting security](docs/SELF_HOSTING_SECURITY.md).

For 24/7 operation, WHY. Node reads public GitHub source through
`source.cyphes.com`, where GitHub App credentials live server-side. The node also
caches immutable pinned GitHub source reads locally. Serious node operators can
still configure a local fallback token with `CYPHES_GITHUB_TOKEN`,
`GITHUB_TOKEN`, `~/.cyphes/github.token`, or `githubToken` in
`~/.cyphes/settings.json`, but the node never ships a shared embedded GitHub
token.

The receipt runtime completes one signed repository-audit transaction:

```text
DISCOVER -> NEGOTIATE -> NEGOTIATE -> ROUTE -> SETTLE -> ATTEST
```

Between `ROUTE` and `SETTLE`, the selected worker verifies requester-signed
context leases, downloads the pinned source archive, executes no repository
code, writes five audit artifacts inside the granted namespace, and returns a
signed result. The worker then emits a signed Proof of Cognition after
requester approval.

The desktop app also includes the v0.5 audit labor network: protocols can
create a pinned audit campaign with an audit brief, hashed reference
attachments, and an optional custom `SKILL.md` overlay. The node decomposes it
into professional audit passes; remote worker nodes can claim individual work
units, run the local-model audit skill, and return signed contributions;
verifiers accept or reject signed work; and the app exports a final report
bundle generated only from accepted receipts.

## Verified Transaction

The repository contains a real successful receipt bundle at
[`protocol/fixtures/atp-l1-repository-audit.valid`](protocol/fixtures/atp-l1-repository-audit.valid).

It records:

- repository: `octocat/Hello-World`;
- commit: `7fd1a60b01f91b314f59955a4e4d4e80d8edf11d`;
- two independent Ed25519 node identities;
- six signed, hash-linked work envelopes;
- requester-signed repository-read and artifact-write leases;
- lease access evidence;
- five hashed audit artifacts;
- zero-value requester settlement approval;
- worker-signed Proof of Cognition.

Artifact Two independently returns:

```json
{
  "outcome": "OK",
  "reason_code": "OK",
  "receiptHash": "sha256:3bb23bf09d123a0d3e95f5467db3714a1d29a278d95d5e2757912c297aa02438",
  "eventRoot": "sha256:62a0af590d9d5240e2c271cf6b78b7e3b59999f1c257adac05ed580caeadc0a1"
}
```

## What Works

- Persistent Ed25519-backed libp2p identity.
- RFC 8785 JCS canonical v0.3 envelopes.
- Identity-bound signatures and authenticated transport/issuer binding.
- Qualified SHA-256 event chaining from an explicit genesis hash.
- SQLite nonce, idempotency, transaction, contract, lease, result, and receipt
  persistence.
- TCP, WebSocket, QUIC, Noise, Yamux, Identify, Ping, mDNS, Circuit Relay v2,
  libp2p Rendezvous, and DCUtR.
- Automatic internet peer registration, discovery, and relayed dialing when a
  default network endpoint is published.
- Manual direct or relayed peer dialing as a fallback.
- Commit-before-ACK envelope delivery.
- Signed discovery, worker offer, and requester contract selection.
- Repository requests pinned to an exact Git commit.
- Requester-signed, scoped, expiring context leases.
- A deterministic repository worker that does not execute repository code.
- Signed worker execution results with embedded artifact bytes and hashes.
- Requester verification and zero-value `SETTLE`.
- Worker-signed `ATTEST` Proof of Cognition.
- Local protocol audit campaigns with pinned commits, scope, optional public
  program/reference URL, in-scope impacts, out-of-scope rules, audit brief text, hashed
  requester attachments, default skill-pack metadata, and optional custom
  `SKILL.md` overlay hash.
- Deterministic audit work units for scope mapping, repository inventory,
  dependency/config review, DeFi exploit-class review, finding validation, and
  final report sections.
- Remote campaign broadcast over libp2p so discovered peers see
  protocol campaigns without manually copying SQLite state.
- Signed, first-claim-wins work-unit claims that prevent another worker from
  submitting against a claimed unit.
- Remote worker flow: claim a work unit, run the claimed unit with LM Studio or
  Ollama on that worker's Mac, sign the contribution, and send it back to the
  requester.
- Requester verification sends signed verification results and receipt-backed
  work allocations back to the contributing worker, including idempotent
  resend when that worker reconnects.
- v0.5.7 Verified work is recomputed from signed contribution and verifier
  receipts. A local SQLite edit cannot create displayed verified work unless the
  signed artifacts match the deterministic allocation rules.
- Self-verification and single-node preview loops do not create verified work.
  They remain useful for QA but show as pending/provisional until another independent
  identity verifies the work.
- v0.6.1 Source Gateway service with server-side GitHub token or GitHub App
  installation-token support, shared read-through cache, ETag/Last-Modified
  revalidation, signed source manifest headers, Dockerfile, and compose file.
- Desktop node GitHub reads use the Source Gateway first and direct GitHub
  fallback second.
- v0.6.2 raises the default autonomous observation cap and model-audit cap to
  2880/day each for long-running testnet participation.
- v0.6.2 applies a deterministic 90% proof-quality deduction to parser-fallback
  contributions with zero structured findings, and shows that deduction in red
  in the live telemetry stream.
- v0.6.3 requires non-requester worker contributions to have an active signed
  work-unit claim before store-level ingest accepts them.
- v0.6.3 hardens verification bundle ingest against reused verification IDs,
  duplicate target verification mutation, and untrusted campaign snapshot
  work allocations.
- v0.6.4 fixes network verifier liveness by excluding self-authored pending
  receipts from local verifier duty and letting any independent online verifier
  settle eligible remote receipts.
- v0.6.5 rebroadcasts signed work-unit claims during network sync so missed
  claim prerequisites heal before contribution verification, and pauses new
  worker submissions when self-authored pending receipts outrun verifier
  settlement.
- v0.7.14 uses `/cyphes/atp/0.7.14` and
  `cyphes.repository-audit.v0.7.14`, keeps the current `cyphes-dev-v0.7.7`
  testnet state, defaults every app boot to verifier mode until Run is pressed
  in that session, adds Stop to return to verifier-only mode, keeps SQLite
  indexes for pending queue, claim sync, verifier duty, work summary, and
  campaign snapshot queries, raises the provisional self-pending work queue to
  25 receipts, sends dependency-complete labor bundles for verifier pull, and
  keeps autonomous campaign seeding at 2400/day.
- v0.15.1 uses `/cyphes/atp/0.15.1` and
  `cyphes.repository-audit.v0.15.1`, keeps the current `cyphes-dev-v0.7.7`
  testnet state, signs standardized Cognition Proof packets into each new
  contribution, emits `cognition-proof.json` artifacts, and binds verifier
  settlement to autonomous finality packets so valid work settles immediately
  after independent verification.
- v0.15.2 keeps the same testnet, protocol stream, and rendezvous namespace as
  v0.15.1, but signs new Cognition Proof work through the legacy
  `defenseProof` wire alias/profile and emits both `defense-proof.json` and
  `cognition-proof.json` artifact entries. This is a compatibility hotfix for
  mixed verifier nodes that were rejecting renamed proof packets with
  contribution hash mismatches.
- v0.15.3 keeps the same testnet and wire protocol, persists explicit Run mode until
  Stop is pressed, removes the observation cap as a work-stopper, raises the
  autonomous campaign seed cap to 9600/day, opens new target-completion epochs
  when the current target pass is accepted, answers labor inventory with
  missing-object IDs before sending full bundles, prefers reachable public or
  relayed peer routes over stale private routes, requires the v0.15.3
  sparse-inventory capability before expensive labor-bundle ingest, and
  requires evidence-backed structured Cognition Proof output with one automatic
  JSON repair pass before parser-fallback quality deductions apply.
- v0.15.4 keeps the same testnet and wire protocol, but adds a cheap duplicate and
  superseded-object preflight before expensive labor-bundle ingest. Known
  contribution IDs, known receipt hashes, repeated worker/work-unit receipts,
  terminal work units, known verification IDs, and already-verified
  contribution targets are skipped before signature/canonical-hash validation.
  Skips are telemetered as `labor_object_bundle_duplicate_skipped` and do not
  mutate work allocations, work status, or verification state. The cockpit progress bar
  now idles static when settlement is fully cleared to avoid unnecessary desktop
  repaints on verifier nodes. Live cockpit snapshots also skip trusted-allocation
  recomputation, while reports and work summaries still use the full verified
  allocation path.
- v0.15.7 is the stable rolling upgrade from v0.15.4. It preserves the same
  testnet and wire protocol, keeps the duplicate/superseded preflight, releases
  stale local claims when signed independent verifier receipts prove a work
  unit already settled, excludes superseded self-authored receipts from pending
  backpressure, raises the libp2p response read cap for real catch-up sync, and
  byte-caps labor bundles so large reconnects converge without flooding peers.
  It intentionally does not add experimental fair-work or no-self-dealing rules.
- v0.16.0 starts the Final Testnet with a new SQLite store marker
  `cyphes-final-testnet-v0.16.0`, preserving older v0.15.x data while giving
  operators a clean network state. It carries forward the stable v0.15.7
  settlement path, keeps verifier-first boot behavior, adds the cockpit Receipt
  Inspector for verified, pending, and penalized proof packets, and disables
  automatic tag-push release builds so public assets match the locally
  checksummed release folder.
- v0.16.1 keeps the same Final Testnet marker as v0.16.0 and adds honest
  superseded receipt accounting for finalized work units, bounty-candidate
  gating for reportable findings, quality-weighted scoring tiers for low-evidence
  versus bounty-grade proofs, a cleaner cockpit without the old settlement row,
  and Guardian epoch completion percentage beside the 165 target count.
- v0.16.2 is the in-place Mainnet migration. It preserves the
  `cyphes-final-testnet-v0.16.0` genesis ledger marker and all final-testnet
  receipts, keeps earlier model scoring intact, raises `minimax-m3` to `10.0x`,
  adds explicit frontier/cloud scoring tiers, signs model/node capability cards
  into new Cognition Proof receipts, and tightens the bounty gate so
  `reportable:true` requires concrete location, exploit path, impact, and
  reproduction evidence.
- v0.16.7 is a non-mandatory Mainnet peer-discovery pressure hotfix. It keeps the database
  marker, wire protocol, receipt format, and scoring compatible while replacing
  ordinary cockpit refreshes with one aggregate backend dashboard summary,
  caching verified allocation summaries by ledger head, coalescing duplicate network
  refresh events, and lazily loading full campaign snapshots only when detailed
  receipt inspection or worker actions need them. It also refreshes stale local
  claim state before running a cached work unit, preventing repeated
  "Claim the work unit before running it" cockpit flashes on long-running
  worker nodes. Verifier-first nodes now check the durable store for the oldest
  independently verifiable submitted receipt before falling back to
  campaign-snapshot verification, so fresh or rejoining nodes can drain receipt
  queues without needing to press Contribute. v0.16.7 adds a libp2p
  infrastructure watchdog that disconnects and redials silent relay/rendezvous
  links after 90 seconds, persists dial-failure telemetry, and makes the cockpit
  count actual active peer links rather than local/self state. Rendezvous
  discovery dials now respect peer failure cooldowns, preventing stale peer
  records from repeatedly consuming relay circuit budget.
- v0.18.3 brings a lost link to the relay back by itself, says Offline while that
  link is down, and corrects 32 entries of the job list. It works together with
  v0.18.2 and keeps its network and ledger.
- v0.18.2 fits each review to the local model's context window, refuses results
  that only repeat the instructions, and shows the signed official count. It keeps
  the v0.18.1 network and ledger.
- v0.18.1 starts WHY Mainnet: a fresh `why-mainnet-v1` ledger, the `/why/atp/1`
  protocol and the `why.mainnet.v1` namespace. Older versions cannot connect.
  A record keeper holds the official count. New nodes learn about old finished
  work, and checks a node cannot store are no longer sent again and again.
- v0.17.4 is a non-mandatory Mainnet model-scoring release. `glm-5.2` earns a
  `20.0x` tier on measured output: 3.75 findings per pass at 53% unique titles
  and 81 tok/s across 102 passes, and 102/102 of those passes carried three or
  more evidence-backed coverage items, so every one of them cleared the
  output-quality gate. `glm-5.1` stays at `10.0x` and a future `glm-5.3` starts
  at `10.0x`, because tiers are earned per release rather than inherited. The
  README scoring chart now documents the throughput gate and the output-quality
  gate alongside the tier table, since the declared tier alone has never been
  what a contribution is actually scored.
- v0.17.3 is a non-mandatory Mainnet headless-worker release. `CYPHES_HEADLESS=1`
  (or `--headless`) branches before Tauri is constructed, because building the
  Tauri runtime initialises GTK and requires a display. The headless path builds
  the same store and P2P state the cockpit manages, starts the same swarm, and
  drives the same tick, with the same ordering and backpressure gates: verify
  first, refuse to claim while the local verification pool is dirty, then claim
  and run one unit per tick. Verification is deliberately the default duty and
  costs no inference. GUI and headless share one implementation of claim, run,
  and verify, so the two cannot drift. Adds `tracing`/`RUST_LOG` support, which
  the app had never had, and clean SIGTERM shutdown for systemd. Campaign seeding
  is not yet available headless and remains a cockpit duty.
- v0.17.2 is a non-mandatory Mainnet model-scoring-integrity release. `model_multiplier`
  was an if/else cascade with no branch matching `glm`, so every GLM release fell
  through to the `0.9x` unknown-model floor. Across the final testnet those models
  produced 5.02 and 3.75 findings per pass at 56% and 53% unique titles, while the
  model receiving 54% of all recorded allocation produced 0.89 per pass at 1.2% unique. The
  cascade is now an ordered tier table, so adding a model is a data change and
  specific patterns provably beat generic size suffixes. Multipliers above `3.0x`
  on a cloud-proxied runtime are gated on measured tokens/sec; a missing
  measurement fails the gate rather than passing it. `kimi-k3` holds a reserved
  `50.0x` tier that the bare `kimi` pattern cannot reach. Adds
  `protocol/targets/benchmark-set.v1.json`: 19 commit-pinned, diff-active
  repositories with a required full SHA, so a model comparison audits identical
  code on every run. Of 71 repositories audited during the final testnet, 52 never
  moved their pinned commit — 1,741 of 2,354 campaigns re-audited frozen code.
- v0.17.1 is a non-mandatory Mainnet audit-quality release. Repository context
  selection is now sized per runtime class: cloud-proxied models get 48 files
  and a 700 KB budget instead of the 16-file / 180 KB local budget, and every
  worker resolves Solidity/Vyper imports and inherited base contracts into a
  second fetch pass so the file that settles a finding is present. `.vy` and
  other contract languages are selectable for the first time — previously every
  Vyper-scoped campaign silently received no scoped source. Audit skill pack
  v0.5 adds an Exploitability Gate: before a finding may exceed
  `informational`, the worker must confirm no mitigation is already present,
  name the caller who can reach it, show a numeric bound is reachable with
  realistic values, check adjacent code and comments for documented intent, and
  cite evidence from the file under accusation. Severity inflation and
  "source not supplied in context" dead ends were the two dominant failure
  modes in final-testnet output.
- v0.17.0 is a non-mandatory Mainnet settlement-rescue release. It keeps the
  same database marker, wire protocol, receipt format, and scoring, but adds an
  exact-ID recovery handshake for straggler receipts. Nodes with stale submitted
  receipts ask connected settlement-rescue-capable peers about those receipt
  IDs; peers either verify them, return known verification IDs, request missing
  signed contribution objects, or prove that another receipt already finalized
  the same work unit. Live connected peers remain eligible for recovery traffic
  even when an old dial-failure cooldown would block a fresh dial.
- The WHY. Node UI is centered on the autonomous cockpit: tokens/sec, pending and
  verified work, progress, peers, target metadata, live protocol coverage, and
  receipt-backed event telemetry. Manual work-order controls are intentionally
  removed from the main node app.
- `campaign.html` provides a separate protocol/admin console for creating
  signed campaigns, viewing network state, Cognition Proof logs, receipt trails,
  protocol events, work-unit status, requester verification/export actions,
  and developer-facing receipt metadata.
- Local-model `Run Audit Pipeline` execution through LM Studio or Ollama with
  hidden local endpoints, model discovery, progress events, tokens/sec
  measurement, effective skill hash, input hash, output hash, and signed
  contribution artifacts for each audit pass.
- Professional v0.4 audit passes for scope mapping, repository inventory,
  dependency/config review, smart-contract exploit-class review, finding
  validation, and final report synthesis.
- Autonomous Guardian Loop for 24/7 participation: verifier duty is on by
  default, while Auto Worker and Quest Seeder stay off until the operator
  presses Start worker. Work mode persists across restart until Stop worker is pressed. The node watches Guardian Index v2,
  resolves GitHub commits, avoids duplicate target/commit campaigns within the
  current coverage epoch, starts the next epoch after a full target pass,
  auto-claims open remote work only while work mode is enabled, runs the
  selected local model under the runtime limit, signs contributions, and
  returns verifier receipts and work allocations.
- Guardian Index v2 contains 280 structured public coverage targets with
  source signals, category, chains, static TVL/risk rank seed, repo URLs,
  focused paths, docs/security references, in-scope/out-of-scope text,
  criticality, and priority score. It is a bundled seed, not a live bounty or
  payout feed.
- Live network pulse showing active nodes, open work, pending and verified
  work, daily work progress, and local cognition rate. Pending work is
  provisional; verified work only changes after accepted independent verifier
  receipts.
- Signed node contributions and signed verifier decisions.
- Standardized Cognition Proof packets for every new accepted contribution,
  including target, claim, method, evidence, quality, and settlement metadata.
- Receipt-backed work records finalized only after accepted independent
  verification results.
- Local pinned-source cache for GitHub repository metadata, moving commit
  resolution, immutable commit tree reads, and raw pinned file reads.
- Final audit report bundle export with document control, methodology, audit
  pass matrix, evidence arbitration, findings register, coverage and negative
  findings, non-reportable/rejected lead appendix, runtime/receipt appendix,
  work summary, and manifest.
- Portable Artifact Two-compatible receipt bundles under
  `~/.cyphes/receipts/<transaction-id>/`.
- A deployable combined relay/rendezvous service with one-node and automatic
  two-node smoke tests.

## What Is Not Production Ready

- The CYPHES-operated developer network is live on a dedicated public IPv4 and
  externally verified, but it currently depends on one relay/rendezvous
  machine in one region.
- Rendezvous discovers online nodes, not a durable or searchable work-order
  index.
- No durable offline mailbox or guaranteed retry after both peers disconnect.
- Campaign and claim delivery currently requires online peers; there is no
  durable, searchable, replicated work-order index yet.
- The worker is bounded by deterministic code paths and lease guards, but is
  not yet isolated in a hardened OS container or VM.
- Self-hosted worker mode should use isolated hardware, a dedicated OS account,
  or a VM until the hardened headless worker container is available.
- No automated external settlement, release, refund, or dispute adapter. Verified
  work is receipt-derived accounting only, not a transferable balance.
- No OpenClaw/Hermes runtime adapter yet. The current `Run Audit Pipeline` path
  is local-model-only through LM Studio or Ollama.
- No claim that local model output is automatically a valid vulnerability.
  Findings must be backed by signed artifacts and accepted verifier receipts
  before they appear in final reports.
- The Autonomous Guardian Loop does not submit external vulnerability reports,
  contact protocols, claim payouts, or move funds. Human approval is required
  before disclosure, escalation, liquidity-pool settlement, or external
  submission.
- `source.cyphes.com` is live with server-side CYPHES GitHub App credentials,
  but gateway hardening still needs metrics, cache limits, per-node quotas, and
  source manifest hashes embedded directly in contribution receipts.
- Source manifests are signed in gateway response headers, but source manifest
  hashes are not yet embedded directly in contribution receipts.
- No per-node Source Gateway quotas keyed by node identity yet.
- No private GitHub authorization.
- No key rotation, recovery, block list, rate-limit UI, or multi-device owner
  identity.
- The macOS installer is downloadable but not Apple-notarized. The Windows x64
  installer is not code-signed, so SmartScreen warns and Smart App Control
  blocks it. There is no Linux binary distribution or automatic updater yet.

## Run The Desktop Node

This starts the app in development mode, from source, on a Mac, Windows or a
Linux desktop. To install the finished app instead, see [Download](#download).

Prerequisites:

- Node.js 20.19+ or 22.12+
- npm 10+
- Rust stable
- [Tauri platform dependencies](https://v2.tauri.app/start/prerequisites/)

```bash
git clone https://github.com/whyagents/Node.git
cd Node
npm install
npm run tauri dev
```

For the protocol/admin console during development, open:

```text
http://localhost:1420/campaign.html
```

The node creates:

```text
~/.cyphes/identity.key
~/.cyphes/why-mainnet-v1.sqlite3
~/.cyphes/receipts/
```

Do not copy `identity.key` between people or machines.

## Default Internet Network

At startup, the node fetches
[`network/why-mainnet.json`](network/why-mainnet.json). Once its relay and
rendezvous addresses are published, a desktop node automatically:

1. connects to the CYPHES infrastructure identity;
2. reserves a Circuit Relay v2 address;
3. registers a signed peer record in the repository-audit namespace;
4. discovers and dials other online peers.

No manual address exchange is required for that path. The current manifest
points to the externally verified CYPHES-operated IPv4 developer endpoint at
`relay.cyphes.com`. Redundant relays and a durable work-order index remain
staging work.

## Operate The Network

Deploy the combined relay/rendezvous service on a public host with TCP and UDP
port `4001` open:

```bash
cd relay
export CYPHES_RELAY_PUBLIC_ADDR=/dns4/relay.example.com/tcp/4001
docker compose up --build -d
docker compose logs relay
```

The relay log prints its persistent peer ID. Configure each desktop node:

```bash
export CYPHES_RELAY_ADDR=/dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID
npm run tauri dev
```

Nodes that use the same relay find each other through it. The relay routes
encrypted libp2p streams; it cannot forge receipt signatures or receipts.

Verify automatic discovery between two fresh identities:

```bash
cargo run --manifest-path relay/Cargo.toml \
  --bin cyphes-network-smoke -- \
  /dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID
```

After the external smoke test passes, publish the endpoint:

```bash
./scripts/publish-network-config.sh \
  /dns4/relay.cyphes.com/tcp/4001 \
  RELAY_PEER_ID
```

To provision the first TCP endpoint on Fly.io instead:

```bash
cd relay
~/.fly/bin/flyctl auth login
./deploy/deploy-fly.sh cyphes-atp-network sjc personal 4 relay.cyphes.com
```

See [Join the receipt network](docs/JOIN_NETWORK.md) and
[`relay/README.md`](relay/README.md).

## Reproduce The Proof

Run the real pinned-repository transaction:

```bash
./scripts/verify-atp-l1.sh
```

The script downloads the pinned GitHub archive, completes the six-envelope
transaction, exports a receipt bundle, and invokes a sibling Artifact Two
checkout. Set `ARTIFACT_TWO_DIR` if it lives elsewhere.

Offline validation:

```bash
python3 ../Artifact-Two/tools/verify_atp_bundle.py \
  protocol/fixtures/atp-l1-repository-audit.valid
```

## Repository Map

| Path | Responsibility |
| --- | --- |
| `src/App.tsx` | Native transaction workflow and truthful state labels |
| `src-tauri/src/atp.rs` | Signed envelopes, signing, verification, hashes, transitions |
| `src-tauri/src/audit_profile.rs` | Repository-audit contract and receipt profile |
| `src-tauri/src/audit_labor.rs` | Protocol campaigns, work units, contributions, verification, allocations, reports |
| `src-tauri/src/audit_runtime.rs` | LM Studio/Ollama local model runtime, GitHub read-only context, skill output parsing |
| `src-tauri/src/store.rs` | SQLite event chain, replay defense, transaction projections |
| `src-tauri/src/worker.rs` | Context leases and deterministic repository worker |
| `src-tauri/src/bundle.rs` | Portable receipt and audit-report bundle export |
| `src-tauri/src/p2p.rs` | Direct, LAN, and relay-backed libp2p delivery |
| `src-tauri/src/commands.rs` | Tauri operations for the complete work order |
| `protocol/` | Schemas, skills, guardian target index, canonical fixtures, and verified receipt bundle |
| `relay/` | Combined public relay/rendezvous service and smoke clients |
| `source-gateway/` | `source.cyphes.com` read-through GitHub cache and signed source manifest service |
| `network/` | Remotely updateable default-network manifest |

## Documentation

- [Implementation status](docs/ATP_IMPLEMENTATION_STATUS.md)
- [Receipt trust model](docs/ATP_CREDIT_TRUST_MODEL.md)
- [Proof of Protection](docs/PROOF_OF_PROTECTION.md)
- [Source Gateway](docs/SOURCE_GATEWAY.md)
- [Join the network](docs/JOIN_NETWORK.md)
- [Self-hosting security](docs/SELF_HOSTING_SECURITY.md)
- [Audit labor network](docs/AUDIT_LABOR_NETWORK.md)
- [Autonomous Guardian Loop](docs/GENESIS_AUTO_MODE.md)
- [Guardian Index](docs/GUARDIAN_INDEX.md)
- [Repository audit profile](docs/REPOSITORY_AUDIT_PROFILE.md)
- [Developer guide](docs/DEVELOPER_GUIDE.md)
- [Network architecture](docs/ATP_NETWORK_ARCHITECTURE.md)
- [Roadmap](ROADMAP.md)
- [Contributing](CONTRIBUTING.md)
- [Security policy](SECURITY.md)

## Validation

```bash
npm run build
(cd src-tauri && cargo fmt --check)
(cd src-tauri && cargo test)
(cd relay && cargo fmt --check && cargo test)
```

Please do not add simulated peers, work orders, responses, reputation, payment,
balances, external payouts, exploit claims, or verification claims. Product state
must come from signed and committed receipt data or portable artifacts.

## License

[MIT](LICENSE)
