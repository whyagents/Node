# Install And Test

## Download The Mainnet Build

### Windows (WHY. Node v0.17.11)

- Windows x64: https://github.com/whyagents/Node/releases/latest/download/WHY-Node_x64-setup.exe

Run the installer. It installs for the current user without administrator
rights and adds Start menu and desktop shortcuts. The installer is not
code-signed yet: when SmartScreen shows **Windows protected your PC**, choose
**More info**, then **Run anyway**. Smart App Control blocks unsigned
installers. An MSI for managed deployment is attached to the
[v0.17.11 release](https://github.com/whyagents/Node/releases/tag/v0.17.11).

### macOS (CYPHES v0.17.10)

macOS installers are published for v0.17.10 under the original CYPHES name.
Build from source for WHY. Node v0.17.11 on macOS.

- Apple Silicon: https://github.com/whyagents/Node/releases/download/v0.17.10/CYPHES_0.17.10_aarch64.dmg
- Intel: https://github.com/whyagents/Node/releases/download/v0.17.10/CYPHES_0.17.10_x64.dmg

Drag the app to Applications. These builds are ad hoc signed but not
Apple-notarized yet, so Control-click the app, select **Open**, then confirm
**Open** the first time. Linux binary distributions are not available yet.

Existing nodes keep using their identity, data directory, and mainnet genesis
ledger. Build from source alongside the published installer by following the
[desktop development instructions](#native-development).

- **WHY. Node** opens as a verifier. Select
  a local LM Studio or Ollama model and press Contribute to create non-duplicate work,
  auto-claim remote work, run bounded audit skill passes, and receive
  receipt-backed ATP Credits after verifier acceptance. Press Stop worker to return
  to verifier-only participation.
- The separate `campaign.html` admin/protocol console is available from source
  for manual campaign creation, verification inspection, ATP proof logs, and
  final report export.
- The Autonomous Guardian Loop does not submit external reports or claim
  payouts; ATP Credits become earned only after accepted verifier receipts.

For self-hosted worker participation, use isolated hardware, a dedicated OS
account, or a VM until the hardened headless worker sandbox ships. Verifier-only
nodes do not need a local model and are the safest default for security teams.
See [Self-hosting security](SELF_HOSTING_SECURITY.md).

## GitHub Access For 24/7 Runs

WHY. Node reads public GitHub repositories to resolve pinned commits and gather
read-only audit context. Unauthenticated GitHub requests are limited per public
IP, so multi-node home QA can exhaust the quota quickly.

For higher quota, configure a local GitHub token on each serious node using one
of:

```bash
export CYPHES_GITHUB_TOKEN=github_pat_...
printf '%s' 'github_pat_...' > ~/.cyphes/github.token
```

The app does not include a shared CYPHES GitHub token. A shared token in a DMG
would be public the moment the app ships.

v0.6.2 also caches immutable pinned GitHub tree and raw-file reads under
`~/.cyphes/source-cache/github/`. For public-scale 24/7 operation, WHY. Node instances
read through the live Source Gateway at `source.cyphes.com`, where GitHub App
credentials stay server-side.

For local Source Gateway QA:

```bash
export CYPHES_SOURCE_GATEWAY_URL=http://127.0.0.1:8080
cargo run --manifest-path source-gateway/Cargo.toml
```

When unset, WHY. Node instances try `https://source.cyphes.com` first, then the Fly
seed fallback at `https://cyphes-source-gateway.fly.dev`, then direct GitHub
reads if gateways are unavailable.

## Native Development

```bash
npm install
npm run tauri dev
```

## Browser Preview

```bash
npm run dev
```

The browser preview is visual-only. Signing, SQLite, execution, and networking
require the Tauri app.

## ATP-L1 Proof

With Artifact Two checked out beside this repository:

```bash
./scripts/verify-atp-l1.sh
```

This runs the ignored network integration test against the pinned
`octocat/Hello-World` archive and verifies the resulting receipt bundle.

Verify the committed bundle without network access:

```bash
python3 ../Artifact-Two/tools/verify_atp_bundle.py \
  protocol/fixtures/atp-l1-repository-audit.valid
```

## Relay And Automatic Discovery

```bash
cd relay
cargo test
docker compose up --build
```

Verify two-node rendezvous discovery:

```bash
cargo run --bin cyphes-network-smoke -- \
  /ip4/127.0.0.1/tcp/4001/p2p/RELAY_PEER_ID
```

See [JOIN_NETWORK.md](JOIN_NETWORK.md) for public deployment, default-network
publication, and the complete two-node UI flow.

## Build Checks

```bash
npm run build
(cd src-tauri && cargo fmt --check && cargo test)
(cd relay && cargo fmt --check && cargo test)
```
