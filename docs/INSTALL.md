# Install And Test

## Download The Mainnet Build

### Windows (WHY. Node v0.17.13)

- Windows x64: https://github.com/whyagents/Node/releases/latest/download/WHY-Node_x64-setup.exe

If an earlier version named CYPHES is installed, uninstall it first. Your identity
and ledger stay in the `.cyphes` folder in your user folder. Keep it. Then run the
installer. It installs for the current user without administrator
rights and adds Start menu and desktop shortcuts. The installer is not
code-signed yet: when SmartScreen shows **Windows protected your PC**, choose
**More info**, then **Run anyway**. Smart App Control blocks unsigned
installers. An MSI for managed deployment is attached to the
[v0.17.13 release](https://github.com/whyagents/Node/releases/tag/v0.17.13).

### macOS (WHY. Node v0.17.13)

1. Download the disk image for your Mac (macOS 11.3 or newer; versions before
   12.3 are not tested on a real Mac) and the
   [SHA-256 checksums](https://github.com/whyagents/Node/releases/download/v0.17.13/SHA256SUMS-macOS.txt) to the same folder:
   - [Apple Silicon (M1 or newer)](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_aarch64.dmg)
   - [Intel](https://github.com/whyagents/Node/releases/download/v0.17.13/WHY-Node_0.17.13_x64.dmg)
2. In Terminal, change to that folder and run the following command.

   ```sh
   shasum -a 256 -c --ignore-missing SHA256SUMS-macOS.txt
   ```

   Continue only if the file you downloaded reports `OK`.
3. Quit any previous copy of WHY Node, including the menu bar app. If an earlier
   version named CYPHES is installed, quit it and move it to the Trash, so two
   copies do not run against the same identity.
4. Open the disk image, drag **WHY Node** to **Applications**, then eject the disk image.
5. Launch **WHY Node** from **Applications**. The app is ad hoc signed and has
   no Apple notarization, so macOS may block the first launch. If it does:
   - Open **System Settings**, choose **Privacy & Security**, scroll down, choose
     **Open Anyway** and confirm. Your Mac may ask for your login password.
   - On macOS 12 or older the button is in **System Preferences**, under
     **Security & Privacy**, **General**.
   - The button is there for about an hour after you try to open the app. If it is
     gone, open the app again.

Existing nodes reuse their identity and ledger in `~/.cyphes`. No reset is required.
Keep that directory when upgrading, and never share the file `identity.key` in it:
it signs for your node. New installations start in verifier mode. After an update,
a worker that was on stays on.

For Linux, on a desktop, a server or WSL2, follow the
[Linux steps in the README](../README.md#linux).

### First launch

- A new installation of **WHY. Node** opens as a verifier. Press Set up worker, choose
  a local LM Studio or Ollama chat model and press Start worker to create non-duplicate work,
  auto-claim remote work, run bounded audit skill passes, and receive
  receipt-backed ATP Credits after verifier acceptance. Press Stop worker to return
  to verifier-only participation.
- The separate `campaign.html` admin/protocol console is available from source
  for manual campaign creation, verification inspection, ATP proof logs, and
  final report export.
- The Autonomous Guardian Loop does not submit external reports or claim
  payouts; ATP Credits become earned only after accepted verifier receipts.
- The balance shows your verified credits at 1 credit = $0.00001. Credits can't be
  redeemed yet, and the final redeem ratio is subject to change.
- The app opens in dark mode. Use the sun or moon button to switch.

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
