# WHY record keeper

One always-on program that keeps the one official count of WHY credits.
It runs beside the relay; see [`relay/README.md`](../relay/README.md).

## The rules it applies

1. **One record keeper.** Its count is the official one. A computer's own screen shows only that computer's estimate.
2. **Clean start.** The count begins at zero the first time the keeper starts, and that date never moves. Work dated earlier stays out.
3. **One job, one payment.** A job is paid once, to the first result received that has a readable answer and a valid check from another computer. Of its checks, the first received is paid. A payment is final.
4. **Only checked work counts.** No pay when the AI was never asked, when its answer could not be read, or when it copied the example from its instructions.

Pay is flat: 100 credits for a job, 135 for the three harder jobs, 40 for the check. These are the app's own base amounts without the bonuses that rest on numbers the worker writes about itself.

## The job desk (built, not open)

With the rules above, a changed app can write a believable answer without asking an AI, and be paid. The job desk closes that gap. It stays closed until the owner gives it a date.

- **The keeper hands out the job.** One computer gets it, for 30 minutes. A job is paid once. It comes back when nobody answered in time, or when its answer failed, and then to another computer.
- **One agreed AI model answers.** `phi4-mini` in Ollama, one exact file, one fixed setting. Then every answer can be checked by any computer with the same file.
- **Reference computers read answers again.** They go through the answer piece by piece and note where the model would have written something else. Computers round differently, so an honest answer may differ where two words were almost equally likely. A single place where the model would clearly have written something else is too many. The rule is in `src/rules.rs`.
- **Nobody knows which answers are read again.** Every one of a computer's first ten; after that the chance is 3 / (1 + answers on hold), never below 3 in 100.
- **Pay is held for a week.** 100 credits for every job. If two reference computers find that an answer did not come from the agreed model, it is not paid, the computer loses half of what it has on hold, and its next ten answers are all read again. On average a faked answer costs more than it could bring. `cargo test --release --test cheats -- --ignored --nocapture` plays this out.
- **Reference computers earn nothing.** An answer is paid only when everything drawn from that computer during the same week has been checked. So while they are away, pay waits.
- **Nobody gets far ahead of the checks.** While an answer waits for its check, the computer can send 20 more, or as many as it had on hold before. Then it gets no more jobs until that answer was read.

Anyone may run as many computers as they like. More computers bring more work, and faking does not become cheaper with their number.

Everything about a settled answer is public: paid ones are listed on `/payments`, failed ones under `failed` in the count. `node desk/check-answer.mjs <id>` rebuilds the job from public code and reads the answer again on your own computer.

### Opening it

1. Release an app with `OPEN = true` in `src-tauri/src/desk.rs`. It works as before until the desk opens, also with a keeper that does not know the desk yet.
2. Make jobs with `node desk/make-jobs.mjs jobs.ndjson`, copy the file to the machine, and add it with `why-keeper add-jobs jobs.ndjson`. Code that is half the same as in an earlier job is skipped: finished answers are public, and an old one would pass for code that hardly changed. Look at `jobsLeft` in the count and add more in time. 10,000 jobs take about 100 MB until they are done, and every answer about 7 KB for good: the volume of 1 GB is full after some 100,000 answers, so make it larger in time.
3. Have at least two reference computers with the agreed model and the worker switched on, always on.
4. Announce the day. Set `KEEPER_REFERENCES` and `KEEPER_WORK_FROM`, and update the keeper. With a mistake in either it does not start, and says why in its log: better no count for a minute than one that pays by the old rules after that day.

From that day on only the desk's jobs are paid. The keeper writes the day into its book when it comes, and never pays by the old rules again. Taking the two settings away closes the desk: nothing is handed out or paid, and what is on hold stays on hold until it opens again.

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
| `KEEPER_WORK_FROM` | The day the job desk opens, like `2027-02-01T00:00:00Z`; without it the desk is closed |
| `KEEPER_REFERENCES` | The reference computers' network names, separated by commas; at least two |
| `KEEPER_WALLETS` | `on` from the day wallet addresses are taken; `off` takes no new ones. Left out, the keeper has never heard of them |

`why-keeper count` prints the count, and `why-keeper add-jobs` adds jobs to the desk. Both open the book the way the keeper does, with the same settings: with `KEEPER_WALLETS=on` either is itself the first `on`, and on a book that has taken addresses either needs the setting.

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

This is acceptable while credits carry no money. It is not enough once they do. The job desk answers the first four, and brings two limits of its own: the keeper's owner has to run the reference computers, and whoever has the keeper and its reference computers decides what is genuine. What they decide is public and can be checked. Somebody with hundreds of new names can also keep other newcomers waiting, because at most 300 jobs are with computers on trial, and can slow the checks down. Computers that have shown real work still get jobs, but their pay may come later.

## Tests

`cargo test --offline` covers the rules, cheating attempts, restarts and a real loopback connection.
`atp.rs`, `audit_labor.rs`, `audit_profile.rs` and `wallet_link.rs` are shared with the app in `src-tauri/src/`.
