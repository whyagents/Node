// Reads the two contracts on Ethereum. It never sends anything and knows no keys.
import { checksummed, keccak, word } from "./tree.mjs";

export const selector = (signature) => keccak(Buffer.from(signature)).slice(0, 10);

/// What a wallet has to send to be paid. Anyone may send it for any wallet.
export function claimData(address, total, proof) {
  const words = [address, total, 96, proof.length, ...proof].map(word);
  return selector("claim(address,uint256,bytes32[])") + words.join("");
}

export function connect(url) {
  if (!url) throw new Error("RPC_URL is not set: the address of an Ethereum node to read from");
  let id = 0;
  async function ask(method, params) {
    // The url often holds a secret, and errors repeat it. So none is passed on.
    const { result, error } = await fetch(url, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({ jsonrpc: "2.0", id: ++id, method, params }),
      signal: AbortSignal.timeout(20_000),
    }).then((response) => response.json()).catch(() => ({}));
    if (error) throw new Error(`the Ethereum node refused ${method}, code ${Number(error.code)}`);
    if (result === undefined) throw new Error("the Ethereum node at RPC_URL did not answer");
    return result;
  }
  return ask;
}

const number = (hex) => BigInt(hex);
const address = (hex) => checksummed("0x" + hex.slice(-40));

export async function sameChain(ask, config) {
  const chainId = Number(await ask("eth_chainId", []));
  if (chainId !== config.chainId) throw new Error(`this is chain ${chainId}, not chain ${config.chainId}`);
}

/// Everything about the contracts at one block.
export async function readChain(ask, config) {
  await sameChain(ask, config);
  const { number: at, timestamp } = await ask("eth_getBlockByNumber", ["latest", false]);
  const read = async (to, signature, args = []) => {
    const answer = await ask("eth_call", [{ to, data: selector(signature) + args.map(word).join("") }, at]);
    if (answer === "0x") throw new Error(`nothing at ${to} answers ${signature}`);
    return answer.slice(2).match(/.{64}/g).map((w) => "0x" + w);
  };
  const token = (signature, ...args) => read(config.token, signature, args);
  const payouts = (signature, ...args) => read(config.payouts, signature, args);
  const [current, waiting] = [await payouts("currentList()"), await payouts("waitingList()")];
  return {
    time: Number(timestamp),
    token: address((await payouts("TOKEN()"))[0]),
    start: Number((await payouts("START()"))[0]),
    maxPerWeek: number((await payouts("MAX_PER_WEEK()"))[0]),
    wait: Number((await payouts("WAIT()"))[0]),
    owner: address((await payouts("owner()"))[0]),
    nextOwner: number((await payouts("pendingOwner()"))[0]),
    poster: address((await payouts("poster()"))[0]),
    guardian: address((await payouts("guardian()"))[0]),
    paused: number((await payouts("paused()"))[0]) === 1n,
    claimedTotal: number((await payouts("claimedTotal()"))[0]),
    recoveryFrom: Number((await payouts("recoveryFrom()"))[0]),
    current: { root: current[0], total: number(current[1]) },
    waiting: { root: waiting[0], total: number(waiting[1]), countsFrom: Number(waiting[2]) },
    supply: number((await token("totalSupply()"))[0]),
    held: number((await token("balanceOf(address)", config.payouts))[0]),
    claimed: async (wallet) => number((await payouts("claimed(address)", wallet))[0]),
  };
}

/// Where the contracts differ from config.json.
export function differences(config, chain) {
  const same = ["token", "start", "maxPerWeek", "wait", "owner", "poster", "guardian", "supply"];
  const wanted = { ...config, start: config.start / 1000 };
  return same.filter((name) => chain[name] !== wanted[name]);
}
