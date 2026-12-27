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

`why-keeper count` prints the count.

## Rules for running it

- Never start it with `KEEPER_RELAY_ADDR` as a test. That joins the live network.
- Run exactly one. Two keepers are two books.
- Use a fresh data folder on the day the official count begins: the first start sets that date.
- Back up the data folder. `keeper.key` is the keeper's identity and stays private.

## Why the count cannot be forged

- **Signed.** The keeper signs every count with `keeper.key`. The app and the checking script hold the matching public identity, `12D3KooWQ1twwRbWsgbpBeRDzGAdiyTrhaLxzuMG4jRx1v461brS`, and refuse anything else.
- **Sealed.** Each payment carries a seal over itself and the payment before it. The database refuses to change or remove one.
- **Open.** `/` is the count, `/payments?after=N` every payment, `/evidence?result=ID` the signed originals behind one.
- **Remembered.** `node check-count.mjs` recomputes all of it. A GitHub workflow does so every hour and notes each new count on the branch `official-count`, so a rewritten past would show, even if WHY did it.

Whoever has `keeper.key` can sign as the keeper. If it is ever lost or stolen, a release with a new identity is needed.

## What it cannot prevent

- One person with two computers, or two keys, can check their own work.
- A changed app can write a believable answer without asking an AI.
- Anyone can create projects, and so jobs.
- The same text handed in for two different jobs is paid twice.
- A computer lists only its newest 512 checks. If the keeper is off for longer than that takes, work is missed.

This is acceptable while credits carry no money. It is not enough once they do.

## Tests

`cargo test --offline` covers the rules, cheating attempts, restarts and a real loopback connection.
`atp.rs`, `audit_labor.rs` and `audit_profile.rs` are shared with the app in `src-tauri/src/`.
