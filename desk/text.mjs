// The exact text of a job. The same source always gives the same text, so anybody can
// rebuild a published job from public code and compare its fingerprint.
import { createHash } from "node:crypto";

export const sha256 = (text) => "sha256:" + createHash("sha256").update(text).digest("hex");

/// What a job may ask. One question at a time: the model is small.
export const QUESTIONS = [
  "Who can call these functions, and can any of them change balances, owners or settings without the right check?",
  "Does this code call another contract or program before its own records are updated, and could that call come back in and profit?",
  "Can a calculation here round the wrong way, overflow, divide by zero or mix up units and decimals?",
  "Which prices, balances or outside values does this code trust, and could somebody move them within one transaction?",
  "Where this code uses signatures, hashes, nonces or deadlines, can an old or foreign one be used again?",
  "Which inputs are not checked, and what happens with zero, an empty or repeated list, or the largest possible number?",
  "Can somebody make these functions fail for everyone else, or leave funds locked in the code?",
];

/// How many pieces the agreed model cuts a text into, about. Measured on 59 jobs, the
/// true number was between 0.76 and 1.03 times this one.
export function size(text) {
  let pieces = 0;
  for (const [part] of text.matchAll(/[A-Za-z]+|\d+|[^\sA-Za-z\d]|\n\s*/g))
    pieces += Math.ceil(part.length / (/^[A-Za-z]/.test(part) ? 6 : /^\d/.test(part) ? 3 : part.length));
  return pieces;
}

/// Code per job, in such pieces. With the question and an answer of 700 it has to fit
/// the agreed window of 4,096, with room to spare: a text that does not fit is cut.
export const MOST = 2400;
const LEAST = 300;

/// Cut a file into pieces of whole lines: [first line, last line], counted from 1.
export function pieces(code) {
  const lines = code.split("\n");
  const found = [];
  let first = 0;
  while (first < lines.length) {
    let long = 0;
    let last = first;
    // The best place to stop is a line that closes something at the left edge.
    let stop = -1;
    while (last < lines.length && long + size("\n" + lines[last]) <= MOST) {
      long += size("\n" + lines[last]);
      if (/^( {4}|\t)?\}\s*$/.test(lines[last]) && long >= MOST / 2) stop = last;
      last++;
    }
    if (last === first) {
      first++; // one line longer than a whole job: not code anybody reads
      continue;
    }
    if (last < lines.length && stop >= first) last = stop + 1;
    if (long >= LEAST) found.push([first + 1, last]);
    first = last;
  }
  return found;
}

const MAX_BYTES = 16 * 1024; // the keeper takes no longer text

/// `source` is { repository, commit, path, lines: [first, last], question }.
export function jobText(source, code) {
  const [first, last] = source.lines;
  const part = code.split("\n").slice(first - 1, last).join("\n");
  // The model's own markers must not come from the code.
  if (part.includes("<|") || part.includes("```") || part.includes("\0")) return null;
  const text =
    "<|system|>You review public source code for security defects. You judge only the code you are shown, you never guess about code you cannot see, and you never claim to have run anything.<|end|>" +
    `<|user|>Project: https://github.com/${source.repository}\n` +
    `File: ${source.path}, lines ${first} to ${last}\n\n` +
    "```\n" + part + "\n```\n\n" +
    `Question: ${QUESTIONS[source.question]}\n\n` +
    "Answer in plain text under these three headings:\n" +
    "What it does: two or three sentences on what this code is for.\n" +
    "What I checked: go through the functions the question is about, one by one. For each, name it and say what prevents the problem, or why it does not.\n" +
    "Findings: write None unless you see a real defect in the lines above. For each defect name the function, who can use it, what happens, and how sure you are.\n" +
    "<|end|><|assistant|>";
  return Buffer.byteLength(text) <= MAX_BYTES ? text : null;
}
