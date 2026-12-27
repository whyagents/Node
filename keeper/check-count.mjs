#!/usr/bin/env node
// Checks the official WHY count from outside, trusting nothing but the keeper's key.
//
//   node check-count.mjs [history.ndjson]
//
// It downloads every payment, recomputes the chain of seals and all totals, and
// checks the signature. With a history file it also checks that every count noted
// there is still part of the chain, and adds today's. Needs Node 20, no packages.
import { createHash, createPublicKey, verify } from "node:crypto";
import { appendFileSync, existsSync, readFileSync } from "node:fs";

const URL_ = process.env.COUNT_URL ?? "https://cyphes-atp-network.fly.dev/";
const KEEPER = process.env.COUNT_KEEPER ?? "urn:libp2p:12D3KooWQ1twwRbWsgbpBeRDzGAdiyTrhaLxzuMG4jRx1v461brS";

const fail = (why) => {
  console.error(`NOT VALID: ${why}`);
  process.exit(1);
};
const get = async (path) => {
  const response = await fetch(new URL(path, URL_), { signal: AbortSignal.timeout(20_000) });
  if (!response.ok) fail(`${path} answered ${response.status}`);
  return response.json();
};
const sorted = (value) =>
  Array.isArray(value)
    ? value.map(sorted)
    : value && typeof value === "object"
      ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])]))
      : value;

function keeperKey(agent) {
  const letters = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  let number = 0n;
  for (const letter of agent.replace("urn:libp2p:", "")) number = number * 58n + BigInt(letters.indexOf(letter));
  const raw = Buffer.from(number.toString(16).padStart(72, "0").slice(-64), "hex");
  const prefix = Buffer.from("302a300506032b6570032100", "hex");
  return createPublicKey({ key: Buffer.concat([prefix, raw]), format: "der", type: "spki" });
}

const { signature, ...count } = await get("/");
const signed = Buffer.from(JSON.stringify(sorted(count)));
if (!signature || !verify(null, signed, keeperKey(KEEPER), Buffer.from(signature, "base64url")))
  fail("the count is not signed by the record keeper");

const payments = [];
while (payments.length < count.jobsPaid) {
  const page = await get(`/payments?after=${payments.at(-1)?.seq ?? 0}`);
  if (!page.length) fail("payments are missing");
  payments.push(...page);
}
payments.length = count.jobsPaid; // newer ones belong to the next count

let last = "start";
let total = 0;
const seals = [last];
const seen = new Set();
const credits = new Map();
for (const p of payments) {
  const { job, result, check, worker, workerCredits, checker, checkerCredits, paidMs } = p;
  const text = JSON.stringify([last, job, result, check, [worker, workerCredits], [checker, checkerCredits], paidMs]);
  const seal = "sha256:" + createHash("sha256").update(text).digest("hex");
  if (p.previous !== last || p.seal !== seal) fail(`payment ${p.seq} was changed`);
  if (worker === checker) fail(`payment ${p.seq} checks itself`);
  for (const once of [`job ${job}`, `result ${result}`, `check ${check}`]) {
    if (seen.has(once)) fail(`${once} was paid twice`);
    seen.add(once);
  }
  credits.set(worker, (credits.get(worker) ?? 0) + workerCredits);
  credits.set(checker, (credits.get(checker) ?? 0) + checkerCredits);
  total += workerCredits + checkerCredits;
  seals.push((last = seal));
}
if (last !== count.lastSeal || total !== count.totalCredits) fail("the totals do not match the payments");
if (count.computers.length !== credits.size || count.computers.some((c) => credits.get(c.computer) !== c.credits))
  fail("a computer's total does not match its payments");

const file = process.argv[2];
if (file) {
  const lines = existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map((l) => JSON.parse(l)) : [];
  for (const old of lines) {
    if (old.countBegan !== count.countBegan) fail("the count was started again");
    if (seals[old.jobsPaid] !== old.lastSeal) fail(`the history changed since ${old.asOf}`);
  }
  if (lines.at(-1)?.lastSeal !== count.lastSeal || !lines.length)
    appendFileSync(file, JSON.stringify({ ...count, signature }) + "\n");
}
console.log(`VALID: ${count.jobsPaid} payments, ${total} credits, ${credits.size} computers, as of ${count.asOf}`);
