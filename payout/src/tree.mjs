// Ethereum addresses, and the fingerprint (Merkle root) of a list.
import { keccak_256 } from "@noble/hashes/sha3";

const bytesOf = (hex) => Buffer.from(hex.slice(2), "hex");
export const keccak = (bytes) => "0x" + Buffer.from(keccak_256(bytes)).toString("hex");
export const word = (value) => BigInt(value).toString(16).padStart(64, "0");

/// The address with its checksum (EIP-55), which is carried by the capitals.
export function checksummed(address) {
  if (!/^0x[0-9a-fA-F]{40}$/.test(address)) throw new Error(`${address} is not an Ethereum address`);
  const letters = address.slice(2).toLowerCase();
  const hash = keccak(Buffer.from(letters)).slice(2);
  return "0x" + [...letters].map((c, i) => (parseInt(hash[i], 16) >= 8 ? c.toUpperCase() : c)).join("");
}

/// Must equal `leafOf` in WhyPayouts.sol.
export function leafOf({ chainId, payouts }, address, total) {
  return keccak(bytesOf(keccak(Buffer.from([chainId, payouts, address, total].map(word).join(""), "hex"))));
}

/// Leaves go in from the end, smallest first; every parent is the hash of its two
/// children, smaller one first. The first entry is the root.
export function treeOf(leaves) {
  if (!leaves.length) return [];
  const tree = Array(leaves.length - 1).concat([...leaves].sort().reverse());
  for (let i = leaves.length - 2; i >= 0; i--) {
    const [a, b] = [tree[2 * i + 1], tree[2 * i + 2]].sort();
    tree[i] = keccak(Buffer.concat([bytesOf(a), bytesOf(b)]));
  }
  return tree;
}

export function proofOf(tree, leaf) {
  let at = tree.lastIndexOf(leaf);
  if (at < 0) throw new Error("not on the list");
  const proof = [];
  for (; at > 0; at = (at - 1) >> 1) proof.push(tree[at % 2 ? at + 1 : at - 1]);
  return proof;
}
