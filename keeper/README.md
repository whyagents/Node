# WHY record keeper

One always-on program that keeps the one official count of WHY credits.
It runs beside the relay; see [`relay/README.md`](../relay/README.md).

## The rules it applies

1. **One record keeper.** Its count is the official one. A computer's own screen shows only that computer's estimate.
2. **Clean start.** The count begins at zero the first time the keeper starts, and that date never moves. Work dated earlier stays out.
3. **One job, one payment.** A job is paid once, to the first result received that has a readable answer and a valid check from another computer. Of its checks, the first received is paid. A payment is final.
4. **Only checked work counts.** No pay when the AI was never asked, when its answer could not be read, or when it copied the example from its instructions.

Pay is flat: 100 credits for a job, 135 for the three harder jobs, 40 for the check. These are the app's own base amounts without the bonuses that rest on numbers the worker writes about itself.

## What it does on the network

It answers WHY Node computers (v0.18.1 or newer) and stores what they send. It has no worker, no checker and no local discovery. It never hands records to another computer, so it cannot change anyone's ledger.

## Settings

| Setting | Meaning |
|---|---|
| `KEEPER_DATA_DIR` | Folder for the book and the keeper's key (required) |
| `KEEPER_LISTEN` | Address to listen on; default is this machine only |
| `KEEPER_PUBLIC_ADDR` | Address others reach it at |
| `KEEPER_RELAY_ADDR` | The relay. **Without it the keeper joins no network** |
| `KEEPER_WEB` | Where the count is published; default `127.0.0.1:8080` |
| `KEEPER_WALLETS` | `on` from the day wallet addresses are taken; `off` takes no new ones. Left out, the keeper has never heard of them |

`why-keeper count` prints the count. It opens the book the way the keeper does, with the same settings: with `KEEPER_WALLETS=on` it is itself the first `on`.

## Rules for running it

- Never start it with `KEEPER_RELAY_ADDR` as a test. That joins the live network.
- Run exactly one. Two keepers are two books.
- Use a fresh data folder on the day the official count begins: the first start sets that date.
- Back up the data folder. `keeper.key` is the keeper's identity and stays private.

## Why the count cannot be forged

- **Signed.** The keeper signs every count with `keeper.key`, including the last seal of the payments and, from the first time it took them, of the wallet addresses. The app and the checking script hold the matching public identity, `12D3KooWQ1twwRbWsgbpBeRDzGAdiyTrhaLxzuMG4jRx1v461brS`, and refuse anything else.
- **Sealed.** Each payment carries a seal over itself and the payment before it. The database refuses to change or remove one.
- **Open.** `/` is the count, `/payments?after=N` every payment, `/evidence?result=ID` the signed originals behind one, and, from the first time the keeper took them, `/wallets?after=N` the wallet addresses computers named.
- **Remembered.** `node check-count.mjs` recomputes all of it. A GitHub workflow does so several times a day and notes each new count on the branch `official-count`, with a copy of every payment and address, so a rewritten past would show, even if WHY did it.

Whoever has `keeper.key` can sign as the keeper. If it is ever lost or stolen, a release with a new identity is needed.

## Wallet addresses

A computer may name one Ethereum address for its earnings. Its record is signed with the computer's own key and comes along with its normal messages. The keeper takes it from a computer that was paid for work at least once, seals it like a payment, and never changes it: the first address stays. The app does not send one yet; see [`payout/`](../payout/README.md).

The keeper takes addresses only with `KEEPER_WALLETS` set to `on`. Until it has been `on` once, it answers as it did before it knew of them: it takes no notice of an address, has no `/wallets`, its count does not mention them, and nothing about them is written into the book. So an update of the keeper for another reason starts nothing. Left out or empty, the setting counts as never given. With any other value but `on` or `off` the keeper does not start. It says in its log whether addresses are taken now, and `walletsNamed` in the count shows everybody that they have been taken at some time.

From the first `on`, the addresses are part of the record. `/wallets` and the two fields in the count stay, whatever the setting says later, and the seals are checked at every start. The keeper then does not start without the setting: a start that forgot it would otherwise stop the taking without a word. To stop it on purpose, write `off`: no new address is taken, and one that comes meanwhile is not kept. An older keeper started on such a book knows nothing of the addresses and stops the taking without a word, so after the first `on` do not go back to an older keeper.

## Restoring it

Everything is in the `keeper` folder of the volume `relay_data`: the book (`official.sqlite3`) and the identity (`keeper.key`). When the keeper alone ends, `relay/start.sh` starts it again and the relay keeps running.

**Keep a copy of the key offline.** Without it a new keeper is a stranger to every released app. The owner makes it, on a USB stick that goes into a drawer, never into this repository or a chat:

```bash
fly ssh sftp get /var/lib/cyphes-relay/keeper/keeper.key ~/keeper.key -a cyphes-atp-network
```

**The book is damaged or gone.** Fly.io takes a snapshot of the volume every day and keeps it for five days, so there is time, but not much. Practise this once before anything depends on it.

1. Write down what the branch `official-count` says last: `countBegan`, `jobsPaid` and `lastSeal`.
2. `fly status -a cyphes-atp-network` and `fly volumes list -a cyphes-atp-network` give the ids of the machine and of its volume. `fly volumes snapshots list <volume id>` gives the snapshots. Choose the newest one from before the damage.
3. `fly volumes create relay_data --snapshot-id <snapshot id> -s 1 -r sjc -a cyphes-atp-network` makes a second volume from it. The old one stays; delete nothing.
4. One after the other, without a break, so that two keepers never run side by side (a stopped machine can be started again by the next visitor):

   ```bash
   fly machine stop <old machine id> -a cyphes-atp-network
   ```
   ```bash
   fly machine clone <old machine id> --attach-volume <new volume id>:/var/lib/cyphes-relay -a cyphes-atp-network
   ```
   ```bash
   fly machine destroy <old machine id> -a cyphes-atp-network
   ```

5. Open <https://cyphes-atp-network.fly.dev/>. `countBegan` must be the same as before, and `jobsPaid` close to it. A count near zero with a new `countBegan` means an empty book: the wrong volume. The keeper does not start on a book whose seals do not hold; then take an older snapshot.
6. The last payment from before the snapshot must be on the branch `official-count` with the same seal.

What was paid after the snapshot is not in the book. The computers offer their newest records again by themselves, and the keeper pays them again with new dates and new seals. The same goes for wallet addresses. So `check-count.mjs` will rightly say that the history changed. On the branch `official-count`, rename `history.ndjson` and `record` so that they carry the date, and say in public what happened.

**The key was stolen.** Restoring does not help. A release with a new identity is needed.

## What it cannot prevent

- One person with two computers, or two keys, can check their own work.
- A changed app can write a believable answer without asking an AI.
- Anyone can create projects, and so jobs.
- The same text handed in for two different jobs is paid twice.
- A computer lists only its newest 512 checks. If the keeper is off for longer than that takes, work is missed.

This is acceptable while credits carry no money. It is not enough once they do.

## Tests

`cargo test --offline` covers the rules, cheating attempts, restarts and a real loopback connection.
`atp.rs`, `audit_labor.rs`, `audit_profile.rs` and `wallet_link.rs` are shared with the app in `src-tauri/src/`.
