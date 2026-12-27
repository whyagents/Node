#!/usr/bin/env node
// Checks the official WHY count from outside, trusting nothing but the keeper's key.
//
//   node check-count.mjs [history.ndjson [copy]]
//
// It downloads every payment, recomputes the chain of seals and all totals, and
// checks the signature (see record.mjs). With a history file it also checks that
// every count noted there is still part of the chain, and adds today's. With a
// folder it keeps a public copy of every payment and wallet address there, so that
// the record does not exist in one place only. Needs Node 20, no packages.
import { appendFileSync, existsSync, mkdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { COUNT_URL, KEEPER, NotValid, oneLine, paymentParts, readCount, readWallets, walletParts } from "./record.mjs";

const ROWS_PER_FILE = 10_000;
const linesOf = (file) =>
  existsSync(file) ? readFileSync(file, "utf8").split("\n").filter(Boolean).map((line) => JSON.parse(line)) : [];

/// Add the new rows to the copy, after checking that the old ones are still true.
function keep(folder, name, rows, parts) {
  const text = (row) => JSON.stringify([row.seq, ...parts(row), row.previous, row.seal]);
  for (let first = 0; first < rows.length; first += ROWS_PER_FILE) {
    const file = join(folder, `${name}-${String(first + 1).padStart(8, "0")}.ndjson`);
    const now = rows.slice(first, first + ROWS_PER_FILE);
    const kept = linesOf(file);
    if (kept.length > now.length || kept.some((row, i) => text(row) !== text(now[i])))
      throw new NotValid(`the ${name} no longer match the copy in ${file}`);
    const fresh = now.slice(kept.length);
    if (fresh.length) appendFileSync(file, fresh.map((row) => JSON.stringify(row) + "\n").join(""));
  }
}

async function main([history, folder]) {
  const url = process.env.COUNT_URL ?? COUNT_URL;
  const { count, signature, payments, seals } = await readCount(url, process.env.COUNT_KEEPER ?? KEEPER);
  // A keeper from before the wallet addresses does not mention them.
  const wallets = "walletsNamed" in count ? await readWallets(url, count) : { rows: [], seals: ["start"] };
  if (history) {
    const lines = linesOf(history);
    for (const old of lines) {
      if (old.countBegan !== count.countBegan) throw new NotValid("the count was started again");
      if (seals[old.jobsPaid] !== old.lastSeal || wallets.seals[old.walletsNamed ?? 0] !== (old.lastWalletSeal ?? "start"))
        throw new NotValid(`the history changed since ${old.asOf}`);
    }
    const last = lines.at(-1);
    if (last?.lastSeal !== count.lastSeal || last.lastWalletSeal !== count.lastWalletSeal)
      appendFileSync(history, JSON.stringify({ ...count, signature }) + "\n");
  }
  if (folder) {
    mkdirSync(folder, { recursive: true });
    keep(folder, "payments", payments, paymentParts);
    keep(folder, "wallets", wallets.rows, walletParts);
  }
  console.log(
    `VALID: ${count.jobsPaid} payments, ${count.totalCredits} credits, ${count.computers.length} computers, as of ${count.asOf}`,
  );
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`NOT VALID: ${oneLine(error.message)}`);
  process.exitCode = 1;
});
