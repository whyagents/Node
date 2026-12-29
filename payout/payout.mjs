#!/usr/bin/env node
// Pays the official WHY count out as tokens, one list a week. See README.md.
//
//   node payout.mjs setup    the commands that create the contracts
//   node payout.mjs build    write the lists that are due
//   node payout.mjs post     the command that posts the newest list
//   node payout.mjs claims   who can claim now, and one command that pays them all
//   node payout.mjs check    compare the chain with the public record, in one line
//
// It only reads. Every transaction is a printed command for the owner's own
// hardware wallet. `--folder` works on another folder with a config.json in it.
import { existsSync, mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { COUNT_URL, KEEPER, NotValid, oneLine, readCount, readWallets } from "../keeper/record.mjs";
import { claimData, connect, differences, readChain, sameChain } from "./src/chain.mjs";
import { extraNeeded, listsDue, settings, tokens } from "./src/rules.mjs";
import { leafOf, proofOf, treeOf } from "./src/tree.mjs";

/// The same address on every chain; it passes many calls on in one transaction.
const MULTICALL = "0xcA11bde05977b3631167028862bE2a173976CA11";
const CLAIMS_PER_COMMAND = 40;
const HOUR = 3600_000;
const RECOVERY_WINDOW = 14 * 86400;
const NONE = "0x" + "0".repeat(64);

const words = process.argv.slice(2);
const at = words.indexOf("--folder");
const folder = at < 0 ? dirname(fileURLToPath(import.meta.url)) : words.splice(at, 2)[1];
const raw = JSON.parse(readFileSync(join(folder, "config.json"), "utf8"));
const wallet = "--ledger --rpc-url $RPC_URL";
const fileOf = (week) => join(folder, "lists", `week-${String(week).padStart(4, "0")}.json`);
const textOf = (list) => JSON.stringify(list, null, 2) + "\n";
const say = (text = "") => console.log(text);

/// The lists as the public record gives them, next to the ones on file.
async function lists(config) {
  const url = process.env.COUNT_URL ?? COUNT_URL;
  const record = await readCount(url, process.env.COUNT_KEEPER ?? KEEPER);
  if (!("walletsNamed" in record.count)) throw new Error("this record keeper does not take wallet addresses yet");
  if (Date.parse(record.count.asOf) < Date.now() - HOUR) throw new Error(`the count is an old one, of ${record.count.asOf}`);
  const wallets = await readWallets(url, record.count);
  const exclusions = JSON.parse(readFileSync(join(folder, "exclusions.json"), "utf8"));
  const due = listsDue({ config, exclusions, record, wallets });
  const onFile = due.filter((list) => existsSync(fileOf(list.week)));
  for (const list of onFile)
    if (readFileSync(fileOf(list.week), "utf8") !== textOf(list))
      throw new NotValid(`the public record no longer gives the list on file for week ${list.week}`);
  if (existsSync(fileOf(due.length))) throw new NotValid(`week ${due.length} is on file, but it is not due yet`);
  return { due, onFile };
}

/// What the wallets of a list can still claim, and what was paid beyond it.
async function standing(chain, list) {
  const open = [];
  let rightly = 0n;
  for (let i = 0; i < list.lines.length; i += 20) {
    const some = list.lines.slice(i, i + 20);
    const paid = await Promise.all(some.map((l) => chain.claimed(l.address)));
    some.forEach(({ address, total }, j) => {
      const [got, all] = [paid[j], BigInt(total)];
      if (got < all) open.push({ address, total, amount: all - got });
      rightly += got < all ? got : all;
    });
  }
  const owed = open.reduce((sum, { amount }) => sum + amount, 0n);
  return { open, owed, beyond: chain.claimedTotal - rightly };
}

/// The chain, with the lists its two fingerprints stand for.
async function compared(config, due) {
  const chain = await readChain(connect(process.env.RPC_URL), config);
  if (chain.time * 1000 < Date.now() - HOUR) throw new Error(`the Ethereum node is behind, at ${date(chain.time)}`);
  const wrong = differences(config, chain);
  if (wrong.length) throw new NotValid(`the contracts do not match config.json: ${wrong.join(", ")}`);
  const listOf = (name) => {
    const { root, total } = chain[name];
    if (root === NONE) return null;
    // The first of them: a week without new work keeps the fingerprint.
    const list = due.find((l) => l.root === root && BigInt(l.total) === total);
    if (!list && name === "current" && wasWrong(config, root)) return null;
    if (!list) throw new NotValid(`the ${name} list on the chain, ${root}, is not one that the public record gives`);
    return list;
  };
  return { chain, current: listOf("current"), waiting: listOf("waiting") };
}

async function setup() {
  const first = settings({ ...raw, status: "on" }, ["token", "payouts"]);
  if (first.start < Date.now()) throw new Error("startsAt is in the past");
  await sameChain(connect(process.env.RPC_URL), first);
  const none = (name) => BigInt(raw[name]) === 0n;
  const [term] = first.terms;
  say(`Supply ${tokens(first.supply)} ${raw.symbol}, all of it to ${raw.owner}`);
  say(`At most ${tokens(first.maxPerWeek)} a week: the supply lasts at least ${first.supply / first.maxPerWeek} weeks`);
  say(`A job of 100 credits pays ${tokens(term.tokensPerCredit * 100n)}, less when a week is above its maximum\n`);
  say("Run in payout/contracts, one at a time. Write each new address into config.json before the next step.\n");
  if (none("token")) {
    say(`forge create src/WhyToken.sol:WhyToken ${wallet} --broadcast --verify --constructor-args ` +
      `"${raw.name}" "${raw.symbol}" ${first.supply} ${raw.owner}`);
  } else if (none("payouts")) {
    say(`forge create src/WhyPayouts.sol:WhyPayouts ${wallet} --broadcast --verify --constructor-args ` +
      [raw.token, raw.owner, raw.poster, raw.guardian, first.start / 1000, first.maxPerWeek, first.wait].join(" "));
  } else {
    await compared(settings(raw), []);
    say("Both contracts are there and match config.json. Set status to \"on\" to begin.");
  }
}

const wasWrong = (config, root) => config.repairs.some((r) => r.wrongRoot === root);

/// A new extra has to be exactly right: a list on file stays as it is, and one
/// above the ceiling could never be posted. An old one stays when less is needed.
async function rightExtra(chain, list, before) {
  const { beyond } = await standing(chain, list);
  const needed = extraNeeded(BigInt(list.total) - BigInt(list.extra), chain.current.total, beyond);
  const right = needed > before ? needed : before;
  if (BigInt(list.extra) !== right)
    throw new NotValid(`week ${list.week} needs a new line in repairs with "extra": "${tokens(right - before).replaceAll(",", "")}"`);
}

async function build(config) {
  const { due, onFile } = await lists(config);
  const { chain, current, waiting } = await compared(config, due);
  const posted = waiting ?? current;
  if (posted && !onFile.includes(posted) && !wasWrong(config, posted.root)) throw new NotValid(`week ${posted.week} is posted, but not on file`);
  const fresh = due.filter((list) => !onFile.includes(list));
  if (fresh.length) await rightExtra(chain, due.at(-1), BigInt(onFile.at(-1)?.extra ?? 0));
  mkdirSync(join(folder, "lists"), { recursive: true });
  for (const list of fresh) {
    writeFileSync(fileOf(list.week), textOf(list));
    const known = new Set((due[list.week - 1]?.lines ?? []).map((l) => l.address));
    say(`Week ${list.week}, ${list.from} to ${list.to}`);
    say(`  ${list.payments.inThisWeek} payments, ${list.credits} credits, ${tokens(list.perCredit)} for each`);
    say(`  adds ${tokens(list.added)}, all lists together ${tokens(list.total)}`);
    say(`  ${list.lines.length} wallets, ${list.lines.filter((l) => !known.has(l.address)).length} of them new. The largest shares:`);
    for (const line of [...list.lines].sort((a, b) => (BigInt(b.added) > BigInt(a.added) ? 1 : -1)).slice(0, 5))
      if (line.added !== "0") say(`    ${line.address}  ${tokens(line.added)}`);
    for (const none of list.without) say(`  no tokens for ${none.computer}, ${none.credits} credits: ${none.reason}`);
  }
  say(fresh.length ? "\nRead it, then publish the new files before you post." : "Nothing new is due.");
}

async function post(config) {
  const { due, onFile } = await lists(config);
  const { chain, current, waiting } = await compared(config, due);
  const list = onFile.at(-1);
  if (waiting) return say(`Week ${waiting.week} is still waiting, until ${date(chain.waiting.countsFrom)}.`);
  if (!list?.root || list.root === current?.root) return say("Nothing to post.");
  say(`Week ${list.week}: ${tokens(list.total)} for ${list.lines.length} wallets, all lists together.`);
  say(`It counts ${config.waitDays} days after it is posted. Check the contract, the fingerprint and the total on the wallet's own screen:\n`);
  say(`cast send ${config.payouts} "postRoot(bytes32,uint256)" ${list.root} ${list.total} --from ${config.poster} ${wallet}`);
}

async function claims(config) {
  const { due } = await lists(config);
  const { chain, current } = await compared(config, due);
  if (!current) return say("None of our lists counts now.");
  const tree = treeOf(current.lines.map((l) => leafOf(config, l.address, l.total)));
  const { open, owed } = await standing(chain, current);
  say(`Week ${current.week} counts. ${open.length} wallets can claim ${tokens(owed)}. The contract holds ${tokens(chain.held)}.`);
  if (chain.held < owed) say(`Send ${tokens(owed - chain.held)} to ${config.payouts} first.`);
  if (chain.paused) return say("Claims are paused.");
  for (const { address, amount } of open) say(`  ${address}  ${tokens(amount)}`);
  for (let i = 0; i < open.length; i += CLAIMS_PER_COMMAND) {
    const calls = open.slice(i, i + CLAIMS_PER_COMMAND).map(({ address, total }) => {
      const proof = proofOf(tree, leafOf(config, address, total));
      // `true`: one claim that fails does not stop the others.
      return `(${config.payouts},true,${claimData(address, total, proof)})`;
    });
    // Without a limit the wallet finds the least gas with which nothing fails
    // outside, and that can be too little for a claim inside.
    say(`\ncast send ${MULTICALL} "aggregate3((address,bool,bytes)[])" "[${calls.join(",")}]" ` +
      `--gas-limit ${100_000 + 130_000 * calls.length} ${wallet}`);
  }
}

/// One line that can be read on a phone, and whether somebody has to act.
async function check(config) {
  const { due } = await lists(config);
  const { chain, current, waiting } = await compared(config, due);
  const { owed, beyond } = current ? await standing(chain, current) : { owed: 0n, beyond: 0n };
  if (current && beyond > BigInt(current.extra))
    throw new NotValid(`${tokens(beyond)} was paid out that no list gives`);
  const recovery = chain.recoveryFrom && chain.time <= chain.recoveryFrom + RECOVERY_WINDOW;
  const act = [
    !current && chain.current.root !== NONE && "A WRONG LIST COUNTS",
    current && waiting === current && "THE LIST THAT COUNTS WAS POSTED AGAIN",
    chain.paused && "CLAIMS ARE PAUSED",
    recovery && `TOKENS CAN BE TAKEN BACK FROM ${date(chain.recoveryFrom)}`,
    chain.nextOwner && "A NEW OWNER IS PROPOSED",
  ].filter(Boolean);
  const newest = due.at(-1);
  const posted = waiting ?? current;
  const parts = [
    ...act,
    current ? `week ${current.week} counts (${current.root.slice(0, 10)})` : (chain.current.root === NONE ? "no list counts yet" : "none of our lists counts"),
    waiting && `week ${waiting.week} waits until ${date(chain.waiting.countsFrom)} (${waiting.root.slice(0, 10)})`,
    newest?.root && newest.root !== posted?.root && `week ${newest.week} is NOT POSTED`,
    `${config.payouts} holds ${tokens(chain.held)}, owes ${tokens(owed)}`,
  ];
  say(`${new Date().toISOString()} ${act.length ? "ATTENTION" : "MATCH"} ${parts.filter(Boolean).join(", ")}`);
  if (act.length) process.exitCode = 1;
}

const date = (seconds) => new Date(seconds * 1000).toISOString().slice(0, 16).replace("T", " ") + " UTC";
const commands = { setup, build, post, claims, check };

async function main([name]) {
  if (!commands[name]) throw new Error(`choose one of: ${Object.keys(commands).join(", ")}`);
  if (name === "setup") return setup();
  if (raw.status !== "on") {
    if (name === "check") process.exitCode = 1;
    return say("OFF: token payouts are not switched on.");
  }
  await commands[name](settings(raw));
}

main(words).catch((error) => {
  const wrong = error instanceof NotValid;
  if (words[0] === "check")
    say(`${new Date().toISOString()} ${wrong ? "MISMATCH" : "COULD NOT CHECK"} ${oneLine(error.message)}`);
  else console.error(`STOPPED: ${oneLine(error.message)}`);
  process.exitCode = wrong ? 1 : 2;
});
