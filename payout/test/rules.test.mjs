import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import { NotValid, keyOf, readCount, readWallets } from "../../keeper/record.mjs";
import { extraNeeded, listsDue, placeholders, settings, tokens, units } from "../src/rules.mjs";
import { checksummed, leafOf, proofOf, treeOf, keccak } from "../src/tree.mjs";
import { Keeper, computer } from "./standin.mjs";

const HOUR = 3600_000;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;
const address = (n) => checksummed("0x" + n.toString(16).padStart(40, "0"));
const [ann, ben, cat] = ["ann", "ben", "cat"].map(computer);
const [annWallet, benWallet, catWallet] = [0xa11, 0xb22, 0xc33].map(address);

const file = {
  status: "on", chainId: 1,
  owner: address(1), poster: address(2), guardian: address(3), token: address(4), payouts: address(5),
  name: "Test", symbol: "TEST", supply: "1000000000", startsAt: "2027-06-07T00:00:00Z",
  maxPerWeek: "1000", waitDays: 6,
  terms: [{ fromWeek: 0, tokensPerCredit: "0.5", weeklyMaximum: "1000" }],
  opening: [], repairs: [],
};
const T0 = Date.parse(file.startsAt);

let keeper;
before(async () => { keeper = await new Keeper().open(); });
after(() => keeper.close());
beforeEach(() => {
  Object.assign(keeper, { payments: [], wallets: [], asOf: T0 + 2 * WEEK });
});
async function due({ exclusions = [], ...changes } = {}) {
  const record = await readCount(keeper.url, keeper.me.id);
  const wallets = await readWallets(keeper.url, record.count);
  return listsDue({ config: settings({ ...file, ...changes }), exclusions, record, wallets });
}
const got = (list) => Object.fromEntries(list.lines.map((l) => [l.address, tokens(l.total)]));

test("addresses: the checksum of EIP-55", () => {
  for (const good of [
    "0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAed", "0xfB6916095ca1df60bB79Ce92cE3Ea74c37c5d359",
    "0xdbF03B407c01E7cD3CBea99509d93f8DDDC8C6FB", "0xD1220A0cf47c7B9Be7A2E6BA89F429762e7b9aDb",
  ]) assert.equal(checksummed(good.toLowerCase()), good);
  assert.throws(() => checksummed("0x5aAeb6053F3E94C9b9A09f33669435E7Ef1BeAe"));
});

test("amounts: text to the smallest unit and back, and nothing vague", () => {
  assert.equal(units("1.5"), 1500000000000000000n);
  assert.equal(tokens(units("1234567.000000000000000001")), "1,234,567.000000000000000001");
  assert.deepEqual([tokens(0n), tokens(units("100")), tokens(units("0.10"))], ["0", "100", "0.1"]);
  for (const bad of ["", "1,000", "-1", "1e3", ".5", "1.", "0.0000000000000000001", 5]) assert.throws(() => units(bad));
});

test("tree: every line of every size can be proved, and no other line", () => {
  const verify = (root, leaf, proof) => root === proof.reduce((node, other) => {
    const [a, b] = [node, other].sort();
    return keccak(Buffer.from(a.slice(2) + b.slice(2), "hex"));
  }, leaf);
  for (let size = 1; size <= 33; size++) {
    const leaves = Array.from({ length: size }, (_, i) => leafOf(file, address(i + 9), i + 1));
    const tree = treeOf(leaves);
    for (const leaf of leaves) assert.ok(verify(tree[0], leaf, proofOf(tree, leaf)));
    assert.ok(!verify(tree[0], leafOf(file, address(9), 2), proofOf(tree, leaves[0])));
  }
});

test("a job pays the fixed rate, and only the computer that did it", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.link(ben, benWallet, T0);
  keeper.pay(ann, 100, T0, ben);
  keeper.pay(ann, 135, T0 + HOUR, ben);
  const [week] = await due();
  assert.deepEqual(got(week), { [annWallet]: "117.5" });
  assert.equal(week.total, String(units("117.5")));
});

test("above the weekly maximum everybody gets the same smaller rate", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.link(ben, benWallet, T0);
  for (let i = 0; i < 30; i++) keeper.pay(i % 3 ? ann : ben, 100, T0 + i);
  const [week] = await due();
  assert.equal(week.perCredit, String(units("1000") / 3000n));
  assert.ok(BigInt(week.total) <= units("1000") && BigInt(week.total) > units("999.999"));
  assert.equal(BigInt(week.lines.find((l) => l.address === annWallet).total),
    2n * BigInt(week.lines.find((l) => l.address === benWallet).total));
});

test("many computers may share one wallet: one line with the sum", async () => {
  for (const c of [ann, ben, cat]) {
    keeper.link(c, annWallet, T0);
    keeper.pay(c, 100, T0);
  }
  assert.deepEqual(got((await due())[0]), { [annWallet]: "150" });
});

test("a week begins and ends to the millisecond, and is due seven days after its end", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.pay(ann, 100, T0 - 1);
  keeper.pay(ann, 100, T0);
  keeper.pay(ann, 100, T0 + WEEK - 1);
  keeper.pay(ann, 100, T0 + WEEK);
  keeper.asOf = T0 + 2 * WEEK - 1;
  assert.deepEqual(await due(), []);
  keeper.asOf = T0 + 3 * WEEK;
  const [first, second] = await due();
  assert.deepEqual([first.credits, second.credits], [200, 100]);
  assert.deepEqual([first.payments.upToHere, second.payments.upToHere], [3, 4]);
  assert.deepEqual([tokens(first.total), tokens(second.total)], ["100", "150"]);
});

test("no address on record in time: no tokens for that week, and none later for it", async () => {
  keeper.pay(ann, 100, T0);
  keeper.pay(ben, 100, T0);
  keeper.pay(ben, 100, T0 + WEEK);
  keeper.link(ann, annWallet, T0 + WEEK + 4 * DAY);
  keeper.link(ben, benWallet, T0 + WEEK + 4 * DAY + 1);
  keeper.asOf = T0 + 3 * WEEK;
  const [first, second] = await due();
  assert.deepEqual(got(first), { [annWallet]: "50" });
  assert.deepEqual(first.without, [{ computer: ben.id, credits: 100, reason: "no address on record in time" }]);
  assert.deepEqual(got(second), { [annWallet]: "50", [benWallet]: "50" });
});

test("a wallet without new work keeps its total, and a quiet week keeps the fingerprint", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.link(ben, benWallet, T0);
  keeper.pay(ann, 100, T0);
  keeper.pay(ben, 100, T0 + 2 * WEEK);
  keeper.asOf = T0 + 4 * WEEK;
  const [first, quiet, third] = await due();
  assert.equal(quiet.root, first.root);
  assert.equal(quiet.previousRoot, first.root);
  assert.deepEqual(got(third), { [annWallet]: "50", [benWallet]: "50" });
});

test("before anybody earned there is no fingerprint to post", async () => {
  const [week] = await due();
  assert.deepEqual([week.root, week.total, week.payments.seal], [null, "0", "start"]);
});

test("the zero address and our own contracts cannot be anybody's wallet", async () => {
  [address(0), file.token, file.payouts].forEach((own, i) => {
    const c = computer(`odd ${i}`);
    keeper.link(c, own, T0);
    keeper.pay(c, 100, T0);
  });
  const [week] = await due();
  assert.deepEqual([week.lines, week.without.length], [[], 3]);
});

test("an exclusion takes one computer out of one week, and says so in the list", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.link(ben, benWallet, T0);
  for (const at of [T0, T0 + WEEK]) for (const c of [ann, ben]) keeper.pay(c, 100, at);
  keeper.asOf = T0 + 3 * WEEK;
  const [first, second] = await due({ exclusions: [{ week: 1, computer: ben.id, reason: "made-up answers", evidence: "…" }] });
  assert.deepEqual(got(first), { [annWallet]: "50", [benWallet]: "50" });
  assert.deepEqual(got(second), { [annWallet]: "100", [benWallet]: "50" });
  assert.deepEqual(second.without, [{ computer: ben.id, credits: 100, reason: "excluded: made-up answers" }]);
});

test("an exclusion that fits nothing stops the list instead of being passed over", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.pay(ann, 100, T0);
  const right = { week: 0, computer: ann.id, reason: "made-up answers", evidence: "" };
  assert.deepEqual((await due({ exclusions: [right, { ...right, week: 9 }] }))[0].lines, []);
  for (const wrong of [
    { week: "0" }, { week: -1 }, { reason: "" }, { computer: ann.id.replace("urn:libp2p:", "") }, { computer: ann.id + " " },
    { computer: undefined }, { computer: ben.id }, { week: 9, computer: "urn:libp2p:12D3Koo" },
  ]) await assert.rejects(due({ exclusions: [{ ...right, ...wrong }] }), Error, JSON.stringify(wrong));
});

test("after a wrong list the total is higher by the published extra, the lines are not", async () => {
  keeper.link(ann, annWallet, T0);
  for (const at of [T0, T0 + WEEK, T0 + 2 * WEEK]) keeper.pay(ann, 100, at);
  keeper.asOf = T0 + 4 * WEEK;
  const plain = await due();
  const wrongRoot = "0x" + "66".repeat(32);
  const lists = await due({ repairs: [{ fromWeek: 1, wrongRoot, extra: "30" }, { fromWeek: 2, wrongRoot, extra: "0.5" }] });
  assert.deepEqual(lists.map((l) => [tokens(l.extra), tokens(l.total)]), [["0", "50"], ["30", "130"], ["30.5", "180.5"]]);
  assert.deepEqual(lists.map((l) => l.root), plain.map((l) => l.root));
});

test("the extra covers what the contract listed last, and what was paid out wrongly", () => {
  assert.equal(extraNeeded(300n, 250n, 0n), 0n);
  assert.equal(extraNeeded(300n, 4000n, 200n), 3700n);
  assert.equal(extraNeeded(300n, 450n, 200n), 200n);
});

test("an endless name costs no time", () => {
  const began = Date.now();
  assert.throws(() => keyOf("urn:libp2p:" + "2".repeat(300_000)), NotValid);
  assert.ok(Date.now() - began < 1000);
});

test("new terms count from their week on", async () => {
  keeper.link(ann, annWallet, T0);
  for (const at of [T0, T0 + WEEK]) keeper.pay(ann, 100, at);
  keeper.asOf = T0 + 3 * WEEK;
  const terms = [...file.terms, { fromWeek: 1, tokensPerCredit: "0.25", weeklyMaximum: "1000" }];
  const [first, second] = await due({ terms });
  assert.deepEqual([tokens(first.added), tokens(second.added)], ["50", "25"]);
});

test("a new contract can begin with what the old one still owed", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.pay(ann, 100, T0);
  const [week] = await due({ opening: [{ address: annWallet, total: "7" }, { address: catWallet, total: "3" }] });
  assert.deepEqual(got(week), { [annWallet]: "57", [catWallet]: "3" });
});

test("a payment that is slipped into a past week changes that week's list", async () => {
  keeper.link(ann, annWallet, T0);
  keeper.pay(ann, 100, T0);
  const [before] = await due();
  keeper.pay(ben, 100, T0 + 1);
  assert.notEqual(JSON.stringify((await due())[0]), JSON.stringify(before));
  keeper.payments.pop();
  keeper.pay(ann, 100, T0 + WEEK);
  assert.equal(JSON.stringify((await due())[0]), JSON.stringify(before));
});

test("a payment dated after the count stops everything", async () => {
  keeper.pay(ann, 100, keeper.asOf + 1);
  await assert.rejects(due(), NotValid);
});

test("a changed record is refused, whatever was changed", async () => {
  const fill = () => {
    Object.assign(keeper, { payments: [], wallets: [] });
    for (let i = 0; i < 9; i++) keeper.pay(ann, 100, T0 + i);
    keeper.link(ann, annWallet, T0);
    keeper.link(ben, benWallet, T0);
  };
  const spoil = {
    "credits": () => { keeper.payments[3].workerCredits = 1000; },
    "who was paid": () => { keeper.payments[3].worker = ben.id; },
    "when": () => { keeper.payments[3].paidMs += WEEK; },
    "a payment taken out": () => { keeper.payments.splice(3, 1); },
    "a wallet": () => { keeper.wallets[0].address = benWallet; },
    "when a wallet came": () => { keeper.wallets[0].receivedMs -= 1; },
    "a wallet signed by somebody else": () => keeper.link(cat, benWallet, T0, ben),
    "a second wallet for one computer": () => keeper.link(ann, benWallet, T0),
    "a wallet record that names another computer": () => keeper.link(cat, catWallet, T0, cat, { computer: ann.id }),
    "a wallet record that names another address": () => keeper.link(cat, catWallet, T0, cat, { address: annWallet }),
    "a wallet record of another kind": () => keeper.link(cat, catWallet, T0, cat, { profile: "why.other/1" }),
    "a wallet record for another network": () => keeper.link(cat, catWallet, T0, cat, { network: "test" }),
    "a job that was paid twice": () => keeper.pay(ann, 100, T0, ben, 3),
    "a computer that checked itself": () => keeper.pay(ann, 100, T0, ann),
    "a row that names another one before it": () => { keeper.payments[3].previous = keeper.payments[1].seal; },
    "a total that does not add up": () => { keeper.count = () => { const { signature, ...count } = Keeper.prototype.count.call(keeper); return keeper.me.signed({ ...count, totalCredits: 1 }); }; },
    // A server in between, without the keeper's key.
    "a wallet left out": () => { const count = keeper.count(); keeper.count = () => count; keeper.wallets.pop(); },
    "a wallet dated earlier, with new seals": () => {
      const count = keeper.count();
      keeper.count = () => count;
      keeper.wallets.pop();
      keeper.link(ben, benWallet, T0 - 1);
    },
    "another keeper": () => { keeper.me = computer("an impostor"); },
  };
  const id = keeper.me.id;
  const read = async () => readWallets(keeper.url, (await readCount(keeper.url, id)).count);
  fill();
  await read();
  for (const [what, change] of Object.entries(spoil)) {
    delete keeper.count;
    fill();
    change();
    await assert.rejects(read(), NotValid, what);
  }
  keeper.me = computer("the keeper");
});

test("the same record gives the same fingerprint on every computer", async () => {
  [ann, ben, cat].forEach((c, i) => {
    keeper.link(c, [annWallet, benWallet, catWallet][i], T0);
    for (let n = 0; n <= i; n++) keeper.pay(c, 100, T0 + n);
  });
  assert.equal((await due())[0].root, "0xc3e25ec4112f31754df77a1bf25f0a165b05f872b05ca27fb3680fd569619385");
});

test("nothing runs while a placeholder is left, or with settings that contradict each other", () => {
  assert.deepEqual(placeholders(file), []);
  const nobody = address(0);
  const wrong = {
    owner: nobody, poster: nobody, guardian: nobody, token: nobody, payouts: nobody, startsAt: null, supply: "0", maxPerWeek: "0",
    terms: [{ fromWeek: 0, tokensPerCredit: "0", weeklyMaximum: "1000" }],
  };
  for (const [name, value] of Object.entries(wrong)) assert.throws(() => settings({ ...file, [name]: value }), /placeholder/, name);
  for (const change of [
    { poster: file.guardian }, { owner: "0x5AAeb6053F3E94C9b9A09f33669435E7Ef1BeAed" }, { waitDays: 2 }, { waitDays: 6.5 },
    { startsAt: "2027-06-07" }, { startsAt: "2027-06-07T00:00:00.500Z" }, { maxPerWeek: "2000000000" },
    { terms: [{ fromWeek: 0, tokensPerCredit: "1", weeklyMaximum: "1001" }] },
    { terms: [{ fromWeek: 1, tokensPerCredit: "1", weeklyMaximum: "1000" }] },
    { terms: [file.terms[0], file.terms[0]] },
    { name: "WHY$(id)" }, { symbol: "WHY`id`" }, { name: 'WHY"' }, { name: "" }, { symbol: "WHY\n" },
    { opening: [{ address: annWallet, total: "7" }, { address: annWallet.toLowerCase(), total: "3" }] },
    { opening: [{ address: annWallet, total: "1000.1" }] },
    { repairs: [{ wrongRoot: "0x" + "66".repeat(32), extra: "1" }] }, { repairs: [{ fromWeek: 1, wrongRoot: "0x66", extra: "1" }] },
  ]) assert.throws(() => settings({ ...file, ...change }), Error, JSON.stringify(change));
});
