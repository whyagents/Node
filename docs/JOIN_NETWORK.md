# Join the WHY. Node Network

## Current Network Model

CYPHES nodes can connect in three real ways:

1. automatic mDNS discovery on one LAN;
2. automatic libp2p Rendezvous discovery through a configured internet relay;
3. direct or relayed multiaddress dialing as a fallback, without a screen for it
   in the desktop app.

Each participant verifies signed ATP messages and commits its own SQLite event
chain. One [record keeper](../keeper/README.md) run by WHY also receives finished
work and keeps the official count of credits.

WHY Mainnet began with v0.18.1. Older versions use the previous network and
cannot connect to it.

The default network manifest is fetched from `network/why-mainnet.json`. It
currently points to the externally verified CYPHES-operated IPv4 developer
endpoint. A node with ordinary internet access can use it without manually
entering another node's address.

The public bootstrap address is:

```text
/dns4/relay.cyphes.com/tcp/4001/p2p/12D3KooWPXJ3VkZt88hTwo1YsqB1fSokLRjgcHc1FRRPawgqc2oQ
```

## Install

On Windows or a Mac, [download the app](../README.md#download) and open it. It
joins the network by itself, and a new installation starts as a verifier. You are
done: the commands below are for Linux, for work on the code, and for people who
run their own relay. The [installation guide](INSTALL.md) has the steps for both
systems.

On Linux, [build the program](../README.md#linux). A server or WSL2 can then run
it [without a screen](../README.md#headless-nodes).

To work on the code, run it from source:

```bash
git clone https://github.com/whyagents/Node.git
cd Node
npm install
npm run tauri dev
```

Each node creates:

```text
~/.cyphes/identity.key
~/.cyphes/why-mainnet-v1.sqlite3
~/.cyphes/receipts/
```

`identity.key` is the node's signing authority. Never share it.

Verifier-only participation is the safest default: join the network without
selecting a local model or pressing **Start worker**. If you run worker mode, use
isolated hardware, a dedicated OS account, or a VM until the hardened headless
worker sandbox ships. See [Self-hosting security](SELF_HOSTING_SECURITY.md).

## Connect On A LAN

Start the app on two computers on the same broadcast network. mDNS should
populate the connected-peer count automatically. Guest Wi-Fi may isolate
clients.

## Connect Through A Relay

Only if you want to run your own relay. The default network already has one.

On a public Linux host:

```bash
cd relay
export CYPHES_RELAY_PUBLIC_ADDR=/dns4/relay.example.com/tcp/4001
docker compose up --build -d
docker compose logs relay
```

Open `4001/tcp` and `4001/udp`. Persist the relay data volume so the relay peer
ID does not change.

Verify the deployment from another machine:

```bash
cargo run --manifest-path relay/Cargo.toml \
  --bin cyphes-relay-smoke -- \
  /dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID
```

Start each desktop node with:

```bash
export CYPHES_RELAY_ADDR=/dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID
npm run tauri dev
```

The node reserves and advertises a circuit address:

```text
/dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID/p2p-circuit/p2p/NODE_PEER_ID
```

Both nodes register signed circuit addresses in the same rendezvous namespace
and discover each other automatically. The nodes authenticate each other end to end.
The relay sees transport metadata and encrypted bytes but cannot create valid
ATP events.

Verify the automatic path before publishing an endpoint:

```bash
cargo run --manifest-path relay/Cargo.toml \
  --bin cyphes-network-smoke -- \
  /dns4/relay.example.com/tcp/4001/p2p/RELAY_PEER_ID
```

For a managed first endpoint, use the Fly.io deployment:

```bash
cd relay
~/.fly/bin/flyctl auth login
./deploy/deploy-fly.sh cyphes-atp-network sjc personal 4 relay.cyphes.com
```

This provisions an always-on TCP relay/rendezvous node with a persistent
identity, verifies automatic discovery, and prepares the default manifest.
The script does not commit the manifest for you.

## Complete One Review

1. Open WHY. Node on both computers. Each shows at least one peer. Open the
   connection status to see the peer's ID and your own.
2. On the first computer, load a chat model in LM Studio, with its local server
   started, or in Ollama. Press **Set up worker**, choose the model and press
   **Start worker**.
3. The worker claims open work, or creates a review of a project from the
   Guardian Index, and runs it on your model. The screen shows its progress.
4. When the review is done, the worker signs a contribution and sends it to the
   network.
5. The second computer, or any other connected node, checks the signed
   contribution automatically and returns a signed verification. It needs no
   model.
6. **Verified credits** rises on the first computer. Select it to inspect the
   receipt.

Verified ATP is not a token transfer or payout. The current repository-audit
contract settles at zero value; v0.6.2 derives displayed earned credits only
from signed contributions that receive accepted verifier receipts from an
independent ATP identity.

## State Meaning

These states belong to the direct repository-audit contract used by the ATP-L1
fixtures. The desktop window does not show them.

| State | Meaning |
| --- | --- |
| `DISCOVERED` | Request is signed and committed |
| `NEGOTIATING` | Worker offer is committed |
| `NEGOTIATED` | Requester selected the exact contract hash |
| `ROUTED` | Worker has verified active requester-signed leases |
| `ROUTED` plus result hash | Signed worker result is stored and verified |
| `SETTLED` | Requester approved the verified result at zero value |
| `ATTESTED` | Worker receipt is committed and a bundle is exported |

## Two Identities On One Machine

```bash
# First node
CYPHES_DATA_DIR=/tmp/cyphes-requester npm run tauri dev

# Second node, after the binary is built
CYPHES_DATA_DIR=/tmp/cyphes-worker src-tauri/target/debug/cyphes-desktop
```

Use separate data directories. One identity must not run as both parties.

## Troubleshooting

**Relay reservation fails**

- Confirm the relay advertises `CYPHES_RELAY_PUBLIC_ADDR`.
- Confirm the relay peer ID in the client address matches the log.
- Open both TCP and UDP port `4001`.
- Run `cyphes-relay-smoke` from outside the relay host.

**Nodes connect but do not exchange a work order**

- Confirm both support `/why/atp/1` (v0.18.1 or newer).
- Keep both online; offline mailbox delivery is not implemented.
- Confirm the target multiaddress ends with the counterparty node peer ID.
- Check the client notice for signature, `prev`, expiry, or lease rejection.

**Audit execution fails**

- Confirm the contract and lease have not expired.
- Confirm the pinned GitHub archive remains publicly downloadable.
- The worker rejects archives over 100 MiB, unsafe paths, links, and more than
  25,000 scanned files.

**Reset a development identity**

```bash
mv ~/.cyphes ~/.cyphes.backup
```

The replacement node has a new ATP identity and no authority over old
transactions.
