# Paying credits out as tokens

**Off.** Nothing here is deployed, no token exists, and credits can't be redeemed. Every address and amount in [`config.json`](config.json) is a placeholder, and the tools refuse to run until all of them are filled in.

## How it works

1. The [record keeper](../keeper/README.md) keeps the official count, as today. Nothing about it changes.
2. A computer names one Ethereum address for its earnings, signed with its own key. The first address stays.
3. Once a week, `payout.mjs build` turns the public count into a list: each wallet and its **lifetime total**. A list is the one before it plus one week. Nothing that is listed ever changes.
4. Only the list's fingerprint and its total are posted to the paying contract. A list **waits six days** (`waitDays`) before it counts. In that time anybody can rebuild it, and a wrong one is cancelled.
5. The contract pays a wallet its lifetime total minus what it already got. Anyone may send the claim; the tokens only ever go to the wallet on the list.

The rules, in [`src/rules.mjs`](src/rules.mjs):

- Week N is the seven days that begin N weeks after `startsAt`, by the keeper's payment time. Its list is made seven days after it ends.
- Tokens per credit are fixed in `terms`. If a week's credits would go above `weeklyMaximum`, everybody gets the same smaller rate. What is not earned is not paid later.
- Only the work itself earns tokens. The check, as it is made today, does not.
- No address on record four days after the week ends: no tokens for that week. Its credits still count towards the week's maximum.
- As many computers as you like, on one wallet or on many. There is no approval and no limit per person.
- [`exclusions.json`](exclusions.json) can take one computer out of one week that is not listed yet, with the reason and the evidence, in public: `{ "week": 3, "computer": "urn:libp2p:…", "reason": "…", "evidence": "…" }`.

The two contracts are in [`contracts/src`](contracts/src). The token has a fixed supply and no owner. The paying contract cannot be upgraded, and its limits cannot be changed.

## Who can do what

| Key | Held by | Can | Cannot |
|---|---|---|---|
| `owner` | a Safe, 2 of 3 hardware keys | pause and unpause, replace the other two keys, take tokens back after 14 days' public notice | change the ceiling, the wait, or what a wallet already got |
| `poster` | a hardware wallet used for nothing else | post a list, cancel a waiting one | pay anybody directly |
| `guardian` | best a second person | pause claims, cancel a waiting list | unpause, post, move tokens |

If the poster key is stolen, a false list still has to wait six days in public. If nobody stops it, the thief gets at most what the contract holds. **So the contract holds what wallets can claim now, and little more.** `payout.mjs claims` says how much that is.

The owner is the last word, and that has a price. It can name itself poster and list its own wallet, so what the contract holds is safe from the owner for `waitDays`, not for 14 days. That happens in public too, and the second check reports it.

## Before it is switched on

- [ ] A credit costs real work: the keeper hands out the jobs, one fixed AI model answers, and reference computers check a random share. That has run for at least four weeks with credits only. **Until then the count is not fit to be paid out**; see [what it cannot prevent](../keeper/README.md#what-it-cannot-prevent).
- [ ] The contracts have had a security review by somebody outside, and have not changed since.
- [ ] The whole path has been rehearsed on a public test network, with the real hardware wallets. Copy this folder, and pass it with `--folder`.
- [ ] The owner has an offline copy of `keeper.key`, and [restoring the keeper](../keeper/README.md#restoring-it) has been practised once.
- [ ] The second check runs (below), and a false alarm made on purpose has reached the phone.
- [ ] The keeper takes wallet addresses (`KEEPER_WALLETS = "on"` under `[env]` in `relay/fly.toml`, then update the keeper; `walletsNamed` in the count shows that it took, and the line stays for every later update), and the app with the wallet field (`OPEN` in `src-tauri/src/wallet.rs`) is out, at least two weeks before `startsAt`.
- [ ] Every text that says credits can't be redeemed is changed, in the app, the README and `docs/`.

## Switching it on

Needs Node 22, [Foundry](https://getfoundry.sh), and `npm ci --ignore-scripts` in this folder.

```bash
export RPC_URL=...            # an Ethereum node to read from and send through
export ETHERSCAN_API_KEY=...  # to publish the contracts' source
```

1. Make the Safe. Fill in everything in `config.json` except `token` and `payouts`. `waitDays` 6 is enough with a second person as guardian; take more without one.
2. `node payout.mjs setup` prints the command that makes the token. Read it, run it, write the new address into `config.json`.
3. `node payout.mjs setup` again: the same for the paying contract.
4. `node payout.mjs setup` a third time compares both contracts with `config.json`.
5. Set `status` to `on` and publish the change.

Amounts are whole tokens, written as text: `"0.5"`. The addresses need their capital letters; they are how a typing mistake is noticed.

## Every week

```bash
node payout.mjs build    # writes the list and says what is new in it
node payout.mjs post     # after the new file is published: the command that posts it
node payout.mjs claims   # when it counts: how much to send, and one command that pays everybody
```

1. Read what `build` says. Look at the largest shares and at new wallets. To leave somebody out, delete the new file, write the exclusion, and build again. After it is published, a file stays as it is.
2. Publish the new file in `lists/` **before** posting, so that others can check it.
3. Compare contract, fingerprint and total on the wallet's own screen.
4. Wait for the line on the phone. It has to say `MATCH`, that **this week** waits, and the first letters of the same fingerprint. If it says that the week is `NOT POSTED`, it went to another contract: do not send any tokens.
5. Six days later: send the contract what `claims` says is missing, then send the claims.

A missed week costs nobody anything. The next list has everything in it, so posting less often is fine.

Terms change by adding a line to `terms` with a later `fromWeek`. A line that was already used must stay as it is.

## The second check

`node payout.mjs check` rebuilds every list from the public record and compares it with the chain. Its line begins with one of these words:

- `MATCH`: everything is as it should be. This is the only one that is not an alarm.
- `ATTENTION`: nothing is false, but something unusual is going on: claims are paused, tokens can be taken back soon, a new owner is proposed, a list was posted twice, or a wrong list still counts.
- `MISMATCH`: the chain or a file says something else than the public record.
- `COULD NOT CHECK`: the keeper or the Ethereum node did not answer, or its answer is too old.
- `OFF`: the fork's `config.json` is not switched on.

It has to run where the computer that builds the lists has no login. Fork this repository from a second account that is only used on the phone. There, switch on Actions, set the variable `PAYOUT_CHECK` to `on` and the secret `RPC_URL`, and run *Payout check* once. It then runs every day, writes its line to the branch `payout-check`, and fails on anything but a match.

- **No line is an alarm too.** GitHub stops scheduled runs in a quiet repository after 60 days.
- The fork uses its own copy of the rules and of `config.json`. That is the point: a change here does not reach it. After a change of `terms` or `exclusions.json`, read the change and then sync the fork.
- It believes the Ethereum node behind `RPC_URL`. Use another one than for posting.

## When something is wrong

| What you see | What to do |
|---|---|
| `MISMATCH`, and the list is waiting | Guardian or owner: `cancelWaiting()`. Then owner: `setPoster(new address)`, or the thief posts again. |
| `MISMATCH`, and the list already counts | Guardian or owner: `pause()`. Then owner: `setPoster(new address)`. Then [mend it](#after-a-wrong-list-counted). |
| The poster key may be stolen | Owner: `setPoster(new address)`. This also drops a waiting list, but not one that counts already: then `pause()` first. |
| The guardian key may be stolen | Owner: `setGuardian(new address)`, then `unpause()` if needed. It cannot take anything. A list it cancelled is posted again and waits its full time. |
| The list that counts was posted again | Owner: `setPoster(new address)`. Nobody loses anything, but it blocks the next list. |
| `build` stops: "no longer gives the list on file" | A past payment, address, exclusion or term was changed. Do not post. Compare with the branch `official-count`. |
| `STOPPED` or `COULD NOT CHECK`, with: this record keeper does not take wallet addresses yet | The keeper was never told to take them, or an older keeper is running. Set `KEEPER_WALLETS = "on"` in `relay/fly.toml` and update the keeper. |
| `STOPPED` or `COULD NOT CHECK`, and nothing else | Try again. After a day, look at the keeper and at the node. |
| A correct list, but a computer is left out by mistake | Pay it from the Safe, and say so in public. |

After a new poster or guardian key, change `config.json` too, here and in the fork. Until then every command stops.

`pause()` does not stop the clock: a list that was waiting may count by the time of `unpause()`. Run `check` first.

### After a wrong list counted

The contract refuses a list with a lower total than the one that counts, and never pays out more than the total. So the next honest list needs a total that is higher than the sum of its lines, by an amount that everybody can see. The lines themselves do not change, and nobody gets more.

1. Pause, and replace the poster key.
2. Add a line to `repairs` in `config.json`, with the first week that is not on file yet: `{ "fromWeek": 12, "wrongRoot": "0x…", "extra": "1", "reason": "…" }`. The wrong root is in the line of the check.
3. When that week is due, `node payout.mjs build` stops and says what this line's `extra` has to be. Write it in, and build again.
4. Publish the change of `config.json` with the new list, read it, and sync the fork. Until then the phone says `MISMATCH`. Then post as usual.
5. When that list counts, send the contract what `claims` says is missing, and `unpause()`.

If much was taken, the honest total can be above the ceiling and be refused with `AboveCeiling`. The ceiling rises every week, so wait, or post less often. If the weeks are always full, there is no end to that wait; then move to a new contract:

### Moving to a new contract

Pause the old one and take its tokens back (`announceRecovery`, 14 days, `recover`). Make a new paying contract with a new `startsAt`. What the old one still owed goes into `opening`, one line per wallet: `{ "address": "0x…", "total": "12.5" }`. It counts against the new ceiling, so `maxPerWeek` has to leave room for it. Move the old `lists/` aside, empty `repairs` and `exclusions.json`, and let `terms` begin at week 0 again: the weeks are counted from the new `startsAt`.

## What this cannot do

- It pays what the official count says. If the count can be cheated, so can this.
- It trusts `keeper.key` and the keeper's clock. Seals show a changed past, not a false present.
- An address is final. Whoever copies a computer's key *before* it named one can name theirs. A new address means a new identity.
- Tokens sent to a wrong address, or to an exchange that does not know the token, are lost.

## Tests

```bash
npm test                      # the rules, and the whole path on a private chain (needs Foundry)
npm run test:contracts        # the contracts, with random sequences against a second set of books
FOUNDRY_PROFILE=long npm run test:contracts   # the long version, before a release
```
