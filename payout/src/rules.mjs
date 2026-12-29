// The rules that turn the official count into a list of wallets and totals.
// Everything here depends only on the public record and the files in this folder,
// so anyone who runs it gets the same lists.
import { NotValid, keyOf } from "../../keeper/record.mjs";
import { checksummed, leafOf, treeOf } from "./tree.mjs";

const DAY = 24 * 60 * 60 * 1000;
const WEEK = 7 * DAY;
/// Addresses close three days before the list is due. A record keeper that is
/// restored from yesterday's copy may then lose one, but never one that is listed.
const ADDRESSES = 4 * DAY;
const NOBODY = "0x" + "0".repeat(40);

/// Token amounts are written as whole tokens, as text because a bare number loses
/// its last digits, and counted in the smallest unit.
export function units(text) {
  const [, whole, part = ""] = (typeof text === "string" && /^(\d+)(?:\.(\d{1,18}))?$/.exec(text)) || [];
  if (whole === undefined) throw new Error(`"${text}" is not an amount of tokens`);
  return BigInt(whole + part.padEnd(18, "0"));
}

export function tokens(amount) {
  const text = BigInt(amount).toString().padStart(19, "0");
  return `${text.slice(0, -18).replace(/\B(?=(\d{3})+$)/g, ",")}.${text.slice(-18)}`.replace(/\.?0+$/, "");
}

/// How much higher than its lines a list's total has to be, so that the contract
/// takes it after `current` and can still pay everybody. Zero, unless a wrong list
/// has counted. `beyond` was paid out by such a list.
export function extraNeeded(lines, current, beyond) {
  return current - lines > beyond ? current - lines : beyond;
}

/// What still has to be filled in before anything may run.
export function placeholders(config, but = []) {
  const missing = ["owner", "poster", "guardian", "token", "payouts"].filter((name) => config[name] === NOBODY);
  if (!config.startsAt) missing.push("startsAt");
  for (const name of ["supply", "maxPerWeek"]) if (units(config[name]) === 0n) missing.push(name);
  if (!config.terms.length || config.terms.some((t) => !units(t.tokensPerCredit) || !units(t.weeklyMaximum)))
    missing.push("terms");
  return missing.filter((name) => !but.includes(name));
}

/// The settings, checked. Numbers are turned into what the contract uses.
export function settings(config, but) {
  const missing = placeholders(config, but);
  if (missing.length) throw new Error(`still a placeholder in config.json: ${missing.join(", ")}`);
  const start = Date.parse(config.startsAt);
  if (!/T.*Z$/.test(config.startsAt) || !Number.isInteger(start / 1000))
    throw new Error("startsAt must be a time in UTC in whole seconds, such as 2027-06-07T00:00:00Z");
  if (!Number.isInteger(config.waitDays) || config.waitDays < 3 || config.waitDays > 30)
    throw new Error("waitDays must be 3 to 30");
  // Both end up inside a printed command.
  if (![config.name, config.symbol].every((text) => /^[A-Za-z0-9]+( [A-Za-z0-9]+)*$/.test(text)))
    throw new Error("name and symbol may only have letters, digits and single spaces");
  const [supply, maxPerWeek] = [units(config.supply), units(config.maxPerWeek)];
  if (maxPerWeek > supply) throw new Error("maxPerWeek is more than the whole supply");
  const roles = ["owner", "poster", "guardian", "token", "payouts"].map((name) => {
    if (checksummed(config[name]) !== config[name]) throw new Error(`${name}: the address has a typing mistake`);
    return config[name];
  });
  if (new Set(roles.filter((r) => r !== NOBODY)).size !== roles.filter((r) => r !== NOBODY).length)
    throw new Error("two of the addresses in config.json are the same");
  const terms = config.terms.map((t) => ({
    fromWeek: t.fromWeek,
    tokensPerCredit: units(t.tokensPerCredit),
    weeklyMaximum: units(t.weeklyMaximum),
  }));
  terms.forEach((t, i) => {
    if (i ? !(t.fromWeek > terms[i - 1].fromWeek) : t.fromWeek !== 0)
      throw new Error("terms must begin at week 0 and go up");
    if (t.weeklyMaximum > maxPerWeek) throw new Error("a weeklyMaximum is above maxPerWeek");
  });
  // The contract allows two weeks' maximum when the first list is due.
  const opening = config.opening.reduce((all, o) => all + units(o.total), 0n);
  if (opening + terms[0].weeklyMaximum > 2n * maxPerWeek)
    throw new Error("opening is too much for the contract's ceiling: raise maxPerWeek");
  if (new Set(config.opening.map((o) => checksummed(o.address))).size !== config.opening.length)
    throw new Error("opening names a wallet twice");
  const repairs = config.repairs.map((r) => {
    if (!Number.isInteger(r.fromWeek) || !/^0x[0-9a-f]{64}$/.test(r.wrongRoot))
      throw new Error("a repair needs fromWeek and wrongRoot");
    return { ...r, extra: units(r.extra) };
  });
  return { ...config, start, supply, maxPerWeek, wait: config.waitDays * 86400, terms, repairs };
}

/// An exclusion that is misspelled must not pass for one that works.
function checkedExclusions(exclusions) {
  for (const { week, computer, reason } of exclusions) {
    if (!Number.isInteger(week) || week < 0 || !reason) throw new Error("an exclusion needs week, computer and reason");
    if (!computer?.startsWith("urn:libp2p:")) throw new Error(`exclusion in week ${week}: write the computer's full name`);
    keyOf(computer);
  }
  return exclusions;
}

/// Every list that is due, from week 0. A week is due seven days after its end.
export function listsDue({ config, exclusions, record, wallets }) {
  const asOf = Date.parse(record.count.asOf);
  const late = record.payments.find((p) => p.paidMs > asOf);
  if (late) throw new NotValid(`payment ${late.seq} is dated after the count`);
  checkedExclusions(exclusions);
  const lists = [];
  const totals = new Map(config.opening.map((o) => [checksummed(o.address), units(o.total)]));
  const refused = [NOBODY, config.token, config.payouts];
  let previousRoot = null;

  for (let week = 0; config.start + (week + 2) * WEEK <= asOf; week++) {
    const from = config.start + week * WEEK;
    const to = from + WEEK;
    const paid = record.payments.filter((p) => p.paidMs >= from && p.paidMs < to);
    // Everything up to here is settled. A payment that is slipped into a past
    // week later on changes this seal, and so no longer matches the list.
    const settled = record.payments.findLastIndex((p) => p.paidMs < to) + 1;
    const known = wallets.rows.filter((w) => w.receivedMs <= to + ADDRESSES);

    // Only the work itself earns tokens. A check, as it is made today, does not.
    const credits = new Map();
    for (const p of paid) credits.set(p.worker, (credits.get(p.worker) ?? 0) + p.workerCredits);

    const added = new Map();
    const without = [];
    const idle = exclusions.find((e) => e.week === week && !credits.has(e.computer));
    if (idle) throw new Error(`exclusions.json: ${idle.computer} earned nothing in week ${week}`);
    const counted = [];
    for (const [computer, earned] of [...credits].sort(([a], [b]) => (a < b ? -1 : 1))) {
      const excluded = exclusions.find((e) => e.week === week && e.computer === computer);
      if (excluded) without.push({ computer, credits: earned, reason: `excluded: ${excluded.reason}` });
      else counted.push([computer, earned]);
    }
    const sum = counted.reduce((all, [, earned]) => all + earned, 0);
    const terms = config.terms.findLast((t) => t.fromWeek <= week);
    const share = sum ? terms.weeklyMaximum / BigInt(sum) : 0n;
    const perCredit = share < terms.tokensPerCredit ? share : terms.tokensPerCredit;
    for (const [computer, earned] of counted) {
      const own = known.find((w) => w.computer === computer);
      const address = own && checksummed(own.address);
      if (!address || refused.includes(address)) {
        const reason = address ? "its address cannot receive tokens" : "no address on record in time";
        without.push({ computer, credits: earned, reason });
        continue;
      }
      const amount = BigInt(earned) * perCredit;
      if (amount) added.set(address, (added.get(address) ?? 0n) + amount);
    }
    for (const [address, amount] of added) totals.set(address, (totals.get(address) ?? 0n) + amount);

    const lines = [...totals]
      .sort(([a], [b]) => (a.toLowerCase() < b.toLowerCase() ? -1 : 1))
      .map(([address, total]) => ({ address, added: String(added.get(address) ?? 0n), total: String(total) }));
    const root = treeOf(lines.map((l) => leafOf(config, l.address, l.total)))[0] ?? null;
    const add = (name) => lines.reduce((all, l) => all + BigInt(l[name]), 0n);
    // After a wrong list the total has to be higher than the sum of the lines.
    const extra = config.repairs.reduce((all, r) => (r.fromWeek <= week ? all + r.extra : all), 0n);
    lists.push({
      week,
      from: new Date(from).toISOString(),
      to: new Date(to).toISOString(),
      addressesUntil: new Date(to + ADDRESSES).toISOString(),
      chainId: config.chainId,
      token: config.token,
      payouts: config.payouts,
      payments: { inThisWeek: paid.length, upToHere: settled, seal: record.seals[settled] },
      wallets: { upToHere: known.length, seal: known.at(-1)?.seal ?? "start" },
      credits: sum,
      perCredit: String(perCredit),
      previousRoot,
      root,
      added: String(add("added")),
      extra: String(extra),
      total: String(add("total") + extra),
      lines,
      without,
    });
    previousRoot = root;
  }
  return lists;
}
