// Reads the official WHY count from outside, trusting nothing but the keeper's key.
// It downloads every payment, recomputes the chain of seals and all totals, and
// checks the signature. Needs no packages. Used by check-count.mjs and by payout/.
import { createHash, createPublicKey, verify } from "node:crypto";

export const COUNT_URL = "https://cyphes-atp-network.fly.dev/";
export const KEEPER = "urn:libp2p:12D3KooWQ1twwRbWsgbpBeRDzGAdiyTrhaLxzuMG4jRx1v461brS";

/// The record was read, and something in it is wrong.
export class NotValid extends Error {}

const sha256 = (text) => "sha256:" + createHash("sha256").update(text).digest("hex");

export const sorted = (value) =>
  Array.isArray(value)
    ? value.map(sorted)
    : value && typeof value === "object"
      ? Object.fromEntries(Object.keys(value).sort().map((key) => [key, sorted(value[key])]))
      : value;

/// A computer's name on the network holds its public key.
export function keyOf(agent) {
  const letters = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
  let number = 0n;
  if (agent.length > 80) throw new NotValid("this is not a computer's name");
  for (const letter of agent.replace("urn:libp2p:", "")) {
    const at = letters.indexOf(letter);
    if (at < 0) throw new NotValid(`${agent} is not a computer's name`);
    number = number * 58n + BigInt(at);
  }
  const hex = number.toString(16).padStart(76, "0");
  // Any other beginning is another kind of key, or not a name at all.
  if (hex.length !== 76 || !hex.startsWith("002408011220")) throw new NotValid(`${agent} is not a computer's name`);
  const prefix = Buffer.from("302a300506032b6570032100", "hex");
  return createPublicKey({ key: Buffer.concat([prefix, Buffer.from(hex.slice(-64), "hex")]), format: "der", type: "spki" });
}

export function signedBy(agent, statement) {
  const { signature, ...rest } = statement;
  const text = Buffer.from(JSON.stringify(sorted(rest)));
  return typeof signature === "string" && verify(null, text, keyOf(agent), Buffer.from(signature, "base64url"));
}

export async function get(url, path) {
  const response = await fetch(new URL(path, url), { signal: AbortSignal.timeout(20_000) });
  if (!response.ok) throw new Error(`${path} answered ${response.status}`);
  return response.json();
}

/// All rows of a sealed table, up to `count`. Newer ones belong to the next statement.
export async function rowsOf(url, path, count) {
  const rows = [];
  while (rows.length < count) {
    const page = await get(url, `${path}?after=${rows.at(-1)?.seq ?? 0}`);
    if (!page.length) throw new NotValid(`${path}: rows are missing`);
    rows.push(...page);
  }
  rows.length = count;
  return rows;
}

/// Recompute the seals of a table. `parts` gives what each row's seal covers.
export function sealsOf(name, rows, parts) {
  const seals = ["start"];
  for (const row of rows) {
    const seal = sha256(JSON.stringify([seals.at(-1), ...parts(row)]));
    if (row.previous !== seals.at(-1) || row.seal !== seal) throw new NotValid(`${name} ${row.seq} was changed`);
    seals.push(seal);
  }
  return seals;
}

/// What a row's seal covers.
export const paymentParts = (p) => [
  p.job, p.result, p.check, [p.worker, p.workerCredits], [p.checker, p.checkerCredits], p.paidMs,
];
export const walletParts = (w) => [w.computer, w.address, w.receivedMs, w.record.signature];

/// For output: text from outside cannot begin a line of its own.
export const oneLine = (text) => String(text).replace(/[\p{C}\p{Zl}\p{Zp}]+/gu, " ").slice(0, 500);

/// The signed count with every payment behind it, all of it checked.
export async function readCount(url = COUNT_URL, keeper = KEEPER) {
  const statement = await get(url, "/");
  if (!signedBy(keeper, statement)) throw new NotValid("the count is not signed by the record keeper");
  const { signature, ...count } = statement;
  const payments = await rowsOf(url, "/payments", count.jobsPaid);
  const seals = sealsOf("payment", payments, paymentParts);

  let total = 0;
  const seen = new Set();
  const credits = new Map();
  for (const { seq, job, result, check, worker, workerCredits, checker, checkerCredits } of payments) {
    if (worker === checker) throw new NotValid(`payment ${seq} checks itself`);
    for (const once of [`job ${job}`, `result ${result}`, `check ${check}`]) {
      if (seen.has(once)) throw new NotValid(`${once} was paid twice`);
      seen.add(once);
    }
    credits.set(worker, (credits.get(worker) ?? 0) + workerCredits);
    // Work the keeper handed out names no checker, because checking it is not paid.
    if (checkerCredits) credits.set(checker, (credits.get(checker) ?? 0) + checkerCredits);
    total += workerCredits + checkerCredits;
  }
  if (seals.at(-1) !== count.lastSeal || total !== count.totalCredits)
    throw new NotValid("the totals do not match the payments");
  if (count.computers.length !== credits.size || count.computers.some((c) => credits.get(c.computer) !== c.credits))
    throw new NotValid("a computer's total does not match its payments");
  return { count, signature, payments, seals };
}

const ADDRESS = /^0x[0-9a-fA-F]{40}$/;

/// The table of wallet addresses, one per computer, as the signed count vouches
/// for it: none left out, none dated otherwise. Each row holds the record that the
/// computer signed itself, so not even the keeper can have written it.
export async function readWallets(url, count) {
  const rows = await rowsOf(url, "/wallets", count.walletsNamed);
  const seals = sealsOf("wallet", rows, walletParts);
  if (seals.at(-1) !== count.lastWalletSeal) throw new NotValid("the wallets do not match the signed count");
  const named = new Set();
  for (const { seq, computer, address, record } of rows) {
    if (named.has(computer)) throw new NotValid(`wallet ${seq}: this computer already has an address`);
    named.add(computer);
    if (record.profile !== "why.wallet-link/1" || record.network !== "why-mainnet-v1")
      throw new NotValid(`wallet ${seq} is another kind of record`);
    if (record.computer !== computer || record.address !== address || !ADDRESS.test(address))
      throw new NotValid(`wallet ${seq} does not match its signed record`);
    if (!signedBy(computer, record)) throw new NotValid(`wallet ${seq} is not signed by its computer`);
  }
  return { rows, seals };
}
