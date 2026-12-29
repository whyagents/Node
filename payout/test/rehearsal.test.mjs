// The whole path on a private chain on this computer: the printed commands are run
// as they are, only signed by a test wallet instead of the hardware one.
// Needs Foundry (forge, cast, anvil); skipped where that is not installed.
import assert from "node:assert/strict";
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { createServer as createWeb } from "node:http";
import { createServer } from "node:net";
import { homedir, tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { fileURLToPath } from "node:url";
import { test } from "node:test";
import { Keeper, computer } from "./standin.mjs";

const PATH = [join(homedir(), ".foundry/bin"), process.env.PATH].join(delimiter);
const env = { ...process.env, PATH };
const here = fileURLToPath(new URL("..", import.meta.url));
const contracts = join(here, "contracts");
const missing = spawnSync("anvil", ["--version"], { env }).status !== 0 && "Foundry is not installed";
/// A free one, so that a chain left over from another run is never mistaken for ours.
const PORT = await new Promise((done) => {
  const server = createServer().listen(0, "127.0.0.1", () => {
    const { port } = server.address();
    server.close(() => done(port));
  });
});
const RPC_URL = `http://127.0.0.1:${PORT}`;
const WEEK = 7 * 86400;
const MULTICALL = "0xcA11bde05977b3631167028862bE2a173976CA11";

test("from an empty chain to paid wallets, and through a stolen key", { skip: missing, timeout: 170_000 }, async (t) => {
  const anvil = spawn("anvil", ["--port", PORT, "--silent"], { env });
  const keeper = await new Keeper().open();
  t.after(() => { anvil.kill(); keeper.close(); });
  const run = (command, args) => execFileSync(command, args, { env, cwd: contracts, encoding: "utf8", stdio: "pipe" }).trim();
  const cast = (...args) => run("cast", [...args, "--rpc-url", RPC_URL]);
  for (let i = 0; ; i++) {
    try { cast("chain-id"); break; } catch (error) { if (i > 50) throw error; }
    await new Promise((go) => setTimeout(go, 100));
  }
  const accounts = JSON.parse(cast("rpc", "eth_accounts"));
  const [owner, poster, guardian, stranger, annWallet, benWallet] = accounts.map((a) => run("cast", ["to-check-sum-address", a]));
  run("forge", ["build"]);
  const multicall = JSON.parse(readFileSync(join(contracts, "out/Multicall.sol/Multicall.json"), "utf8"));
  cast("rpc", "anvil_setCode", MULTICALL, multicall.deployedBytecode.object);

  const folder = mkdtempSync(join(tmpdir(), "payout-"));
  const save = (name, value) => writeFileSync(join(folder, name), JSON.stringify(value));
  const start = (Math.floor(Date.now() / 3600_000) + 2) * 3600;
  const config = {
    ...JSON.parse(readFileSync(join(here, "config.json"), "utf8")),
    chainId: 31337, owner, poster, guardian, supply: "1000000", maxPerWeek: "1000",
    startsAt: new Date(start * 1000).toISOString(),
    terms: [{ fromWeek: 0, tokensPerCredit: "0.5", weeklyMaximum: "1000" }],
  };
  save("config.json", config);
  save("exclusions.json", []);
  // Not in this process: the stand-in keeper has to be able to answer meanwhile.
  let node = RPC_URL;
  const tool = (name) => new Promise((done) => {
    const child = spawn(process.execPath, [join(here, "payout.mjs"), name, "--folder", folder], {
      env: { ...env, RPC_URL: node, COUNT_URL: keeper.url, COUNT_KEEPER: keeper.me.id },
    });
    let text = "";
    for (const stream of [child.stdout, child.stderr]) stream.on("data", (part) => { text += part; });
    child.on("close", (code) => done({ text, code }));
  });
  /// Run what was printed. A shell reads it, as it would the owner's paste.
  const obey = (text, from) => {
    const line = text.split("\n").find((l) => /^(cast|forge) /.test(l));
    assert.ok(line, `no command in:\n${text}`);
    const command = line.replace("--ledger", "--unlocked").replace(" --verify", "").replace(/ --from \S+/, "").replace("--unlocked", `--unlocked --from ${from}`);
    return execFileSync("sh", ["-c", command], { env: { ...env, RPC_URL }, cwd: contracts, encoding: "utf8" });
  };
  const at = (seconds) => {
    cast("rpc", "evm_setNextBlockTimestamp", String(seconds));
    cast("rpc", "evm_mine");
    keeper.asOf = seconds * 1000;
  };
  const balance = (who) => cast("call", config.token, "balanceOf(address)(uint256)", who).split(" ")[0];
  const send = (from, ...args) => cast("send", ...args, "--unlocked", "--from", from);
  const says = async (name, code, pattern) => {
    const answer = await tool(name);
    assert.match(answer.text, pattern);
    assert.equal(answer.code, code, answer.text);
    return answer.text;
  };

  const lists = () => readdirSync(join(folder, "lists")).sort().map((name) => JSON.parse(readFileSync(join(folder, "lists", name), "utf8")));

  // The two contracts.
  save("config.json", { ...config, chainId: 1 });
  await says("setup", 2, /this is chain 31337/);
  save("config.json", config);
  for (const name of ["token", "payouts"]) {
    const made = obey((await tool("setup")).text, stranger);
    config[name] = /Deployed to: (0x\w{40})/.exec(made)[1];
    save("config.json", config);
  }
  save("config.json", { ...config, chainId: 1 });
  await says("setup", 2, /this is chain 31337/);
  save("config.json", config);
  await says("setup", 0, /match config\.json/);
  await says("check", 1, /^OFF/);
  config.status = "on";
  save("config.json", config);
  assert.equal(balance(owner), "1000000000000000000000000");

  // Week 0: Ann works on two computers, Ben on one, Cat has no address.
  const [ann, annToo, ben, cat] = ["ann", "ann too", "ben", "cat"].map(computer);
  keeper.link(ann, annWallet, start * 1000);
  keeper.link(annToo, annWallet, start * 1000);
  for (const c of [ann, annToo, ben, cat]) keeper.pay(c, 100, start * 1000 + 1);
  keeper.link(ben, benWallet, start * 1000 + 5);
  at(start + 2 * WEEK - 1);
  await says("build", 0, /Nothing new is due/);
  at(start + 2 * WEEK);
  await says("build", 0, /no tokens for \S+, 100 credits: no address/);
  await says("check", 0, /MATCH no list counts yet, week 0 is NOT POSTED, 0x\w{40} holds 0/);
  obey(await says("post", 0, /postRoot/), poster);
  await says("check", 0, /MATCH no list counts yet, week 0 waits until/);
  await says("post", 0, /still waiting/);
  await says("claims", 0, /None of our lists counts now/);

  // It counts, but the contract is empty: the claims fail and nothing is lost.
  at(start + 2 * WEEK + 6 * 86400 + 60);
  await says("check", 0, /MATCH week 0 counts .*holds 0, owes 150$/m);
  let claims = await says("claims", 0, new RegExp(`2 wallets can claim 150[^]*Send 150 to ${config.payouts} first`));
  obey(claims, stranger);
  assert.equal(balance(annWallet), "0");
  send(owner, config.token, "transfer(address,uint256)", config.payouts, "150000000000000000000");
  claims = await says("claims", 0, /The contract holds 150\./);
  obey(claims, stranger);
  assert.deepEqual([annWallet, benWallet, config.payouts].map(balance), ["100000000000000000000", "50000000000000000000", "0"]);
  await says("claims", 0, /0 wallets can claim 0/);
  send(guardian, config.payouts, "pause()");
  assert.doesNotMatch(await says("claims", 0, /Claims are paused/), /cast send/);
  await says("check", 1, /ATTENTION CLAIMS ARE PAUSED, week 0/);
  send(owner, config.payouts, "unpause()");
  send(owner, config.payouts, "announceRecovery(uint256)", "1");
  await says("check", 1, /ATTENTION TOKENS CAN BE TAKEN BACK FROM 20/);
  send(owner, config.payouts, "cancelRecovery()");
  send(owner, config.payouts, "transferOwnership(address)", stranger);
  await says("check", 1, /ATTENTION A NEW OWNER IS PROPOSED/);
  send(owner, config.payouts, "transferOwnership(address)", "0x" + "0".repeat(40));
  send(poster, config.payouts, "postRoot(bytes32,uint256)", lists()[0].root, "150000000000000000000");
  await says("check", 1, /ATTENTION THE LIST THAT COUNTS WAS POSTED AGAIN/);
  send(guardian, config.payouts, "cancelWaiting()");
  await says("check", 0, /MATCH week 0 counts/);

  // Two weeks later, one post covers both. Nobody loses what was not claimed.
  keeper.pay(ann, 135, (start + WEEK) * 1000);
  keeper.pay(ben, 100, (start + 2 * WEEK) * 1000);
  at(start + 4 * WEEK);
  await says("build", 0, /Week 1[^]*Week 2/);
  assert.equal(lists().length, 3);
  obey(await says("post", 0, /Week 2/), poster);

  // The poster's key is stolen: a list of the thief's own. The check sees it, the
  // stop key ends it, and the real list is posted again.
  at(start + 4 * WEEK + 7 * 86400);
  await says("check", 0, /MATCH week 2 counts/);
  send(poster, config.payouts, "postRoot(bytes32,uint256)", "0x" + "66".repeat(32), "4000000000000000000000");
  await says("check", 1, /MISMATCH the waiting list/);
  await says("post", 1, /STOPPED: the waiting list/);
  send(guardian, config.payouts, "cancelWaiting()");
  send(poster, config.payouts, "postRoot(bytes32,uint256)", lists().at(-1).root, "4000000000000000000000");
  await says("check", 1, /MISMATCH the waiting list/);
  send(guardian, config.payouts, "cancelWaiting()");
  await says("check", 0, /MATCH week 2 counts/);
  send(owner, config.token, "transfer(address,uint256)", config.payouts, "117500000000000000000");
  obey(await says("claims", 0, /2 wallets can claim 117\.5/), stranger);
  assert.deepEqual([annWallet, benWallet, config.payouts].map(balance), ["167500000000000000000", "100000000000000000000", "0"]);

  // The past is changed: on file, in the exclusions, in the record.
  const file = join(folder, "lists", "week-0000.json");
  const text = readFileSync(file, "utf8");
  writeFileSync(file, text.replace(annWallet, stranger));
  await says("check", 1, /MISMATCH the public record no longer gives the list on file for week 0/);
  rmSync(file);
  rmSync(file.replace("week-0000", "week-0002"));
  await says("build", 1, /STOPPED: week 2 is posted, but not on file/);
  writeFileSync(file, text);
  writeFileSync(file.replace("week-0000", "week-0004"), "{}");
  await says("check", 1, /MISMATCH week 4 is on file, but it is not due yet/);
  rmSync(file.replace("week-0000", "week-0004"));
  save("exclusions.json", [{ week: 0, computer: ben.id, reason: "late", evidence: "" }]);
  await says("build", 1, /STOPPED: the public record no longer gives/);
  save("exclusions.json", []);
  keeper.payments[0].workerCredits = 1;
  await says("check", 1, /MISMATCH payment 1 was changed/);
  keeper.payments[0].workerCredits = 100;
  await says("check", 0, /MATCH/);

  // A false list slips through, pays the thief, and is mended in the same contract.
  const loot = "300000000000000000000";
  const wrongRoot = cast("call", config.payouts, "leafOf(address,uint256)(bytes32)", stranger, loot);
  send(poster, config.payouts, "postRoot(bytes32,uint256)", wrongRoot, "4000000000000000000000");
  send(owner, config.token, "transfer(address,uint256)", config.payouts, loot);
  at(start + 5 * WEEK + 6 * 86400 + 600);
  send(stranger, config.payouts, "claim(address,uint256,bytes32[])", stranger, loot, "[]");
  await says("check", 1, /MISMATCH the current list on the chain, 0x\w{64}, is not one/);
  send(guardian, config.payouts, "pause()");
  send(owner, config.payouts, "setPoster(address)", annWallet);
  config.poster = annWallet;
  save("config.json", config);
  await says("build", 1, /STOPPED: the current list/);
  config.repairs = [{ fromWeek: 3, wrongRoot, extra: "1", reason: "stolen poster key" }];
  save("config.json", config);
  await says("check", 1, /ATTENTION A WRONG LIST COUNTS, CLAIMS ARE PAUSED/);
  keeper.pay(ben, 100, (start + 3 * WEEK) * 1000 + 5);
  const needs = /STOPPED: week 3 needs a new line in repairs with "extra": "([\d.]+)"/;
  const [, extra] = needs.exec(await says("build", 1, /STOPPED/));
  // Nothing or too much is refused as well: a list on file cannot be taken back.
  for (const wrong of ["0", `1${extra}`]) {
    config.repairs[0].extra = wrong;
    save("config.json", config);
    assert.equal(needs.exec(await says("build", 1, /STOPPED/))[1], extra);
  }
  config.repairs[0].extra = extra;
  save("config.json", config);
  await says("build", 0, /Week 3/);
  obey(await says("post", 0, /postRoot/), annWallet);
  await says("check", 1, /week 3 waits until/);
  at(start + 6 * WEEK + 5 * 86400 + 3600);
  send(owner, config.payouts, "unpause()");
  send(owner, config.token, "transfer(address,uint256)", config.payouts, "50000000000000000000");
  obey(await says("claims", 0, /1 wallets can claim 50[^]*--gas-limit 230000 /), stranger);
  assert.equal(balance(benWallet), "150000000000000000000");
  await says("check", 0, /MATCH week 3 counts/);
  save("config.json", { ...config, repairs: [] });
  await says("check", 1, /MISMATCH/);
  save("config.json", config);
  // The right list with a wrong total, and nothing new for a week. The next list
  // is then the one that is there, with its total explained.
  send(annWallet, config.payouts, "postRoot(bytes32,uint256)", lists().at(-1).root, "4100000000000000000000");
  await says("check", 1, /MISMATCH the waiting list/);
  at(start + 7 * WEEK + 5 * 86400);
  await says("check", 1, /MISMATCH the current list/);
  config.repairs.push({ fromWeek: 4, wrongRoot: lists().at(-1).root, extra: "1", reason: "stolen poster key" });
  save("config.json", config);
  await says("build", 1, /STOPPED: week 5 needs a new line in repairs with "extra": "100"/);
  config.repairs[1].extra = "100";
  save("config.json", config);
  await says("build", 0, /Week 4[^]*Week 5/);
  await says("post", 0, /Nothing to post/);
  await says("check", 0, /MATCH week 4 counts/);
  // The weeks after it need no more.
  keeper.pay(ann, 100, (start + 6 * WEEK) * 1000);
  at(start + 8 * WEEK);
  await says("build", 0, /Week 6/);
  await says("check", 0, /MATCH week 4 counts .*week 6 is NOT POSTED/);
  // The same wrong list a second time is not covered by the repair.
  send(annWallet, config.payouts, "postRoot(bytes32,uint256)", wrongRoot, "4100000000000000000000");
  await says("check", 1, /MISMATCH the waiting list/);
  send(owner, config.payouts, "cancelWaiting()");
  // More went out than any list gives. No call can do that; the check would see it.
  const layout = JSON.parse(run("forge", ["inspect", "WhyPayouts", "storageLayout", "--json"])).storage;
  const { slot } = layout.find((s) => s.label === "claimedTotal");
  const real = cast("storage", config.payouts, slot);
  cast("rpc", "anvil_setStorageAt", config.payouts, "0x" + Number(slot).toString(16), "0x" + (10n ** 24n).toString(16).padStart(64, "0"));
  await says("check", 1, /MISMATCH [\d,.]+ was paid out that no list gives/);
  cast("rpc", "anvil_setStorageAt", config.payouts, "0x" + Number(slot).toString(16), real);
  await says("check", 0, /MATCH week 4 counts/);

  // Other settings than on the chain, and a chain that is away.
  save("config.json", { ...config, maxPerWeek: "1001" });
  await says("check", 1, /MISMATCH the contracts do not match config\.json: maxPerWeek/);
  save("config.json", config);

  // Old answers: from the keeper, from the node. And a keeper without wallets.
  const { asOf } = keeper;
  keeper.asOf = Date.now() - 2 * 3600_000;
  await says("check", 2, /COULD NOT CHECK the count is an old one/);
  keeper.asOf = asOf;
  keeper.count = () => {
    const { signature, walletsNamed, lastWalletSeal, ...count } = Keeper.prototype.count.call(keeper);
    return keeper.me.signed(count);
  };
  await says("check", 2, /COULD NOT CHECK this record keeper does not take wallet addresses yet/);
  delete keeper.count;
  const behind = createWeb(async (request, response) => {
    let body = "";
    for await (const part of request) body += part;
    const answer = await (await fetch(RPC_URL, { method: "POST", headers: { "content-type": "application/json" }, body })).json();
    if (answer.result?.timestamp) answer.result.timestamp = "0x" + (Math.floor(Date.now() / 1000) - 7200).toString(16);
    response.end(JSON.stringify(answer));
  });
  await new Promise((ready) => behind.listen(0, "127.0.0.1", ready));
  t.after(() => behind.close());
  node = `http://127.0.0.1:${behind.address().port}`;
  await says("check", 2, /COULD NOT CHECK the Ethereum node is behind/);
  node = "http://user:secret@127.0.0.1:1/key";
  await says("check", 2, /COULD NOT CHECK the Ethereum node at RPC_URL did not answer$/m);
  node = RPC_URL;
  anvil.kill();
  await says("check", 2, /COULD NOT CHECK the Ethereum node at RPC_URL did not answer$/m);
});
