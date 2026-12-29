import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { jobsIn } from "./make-jobs.mjs";
import { recheck } from "./recheck.mjs";
import { jobText, MOST, pieces, QUESTIONS, sha256, size } from "./text.mjs";

const code = Array.from({ length: 900 }, (_, i) =>
  i % 9 === 8 ? "    }" : `        balances[account${i}] = balances[account${i}] + ${i} * rate;`).join("\n");
const source = { repository: "example/project", commit: "0".repeat(40), path: "src/Vault.sol", lines: [1, 40], question: 1 };

describe("the text of a job", () => {
  it("never changes for the same source", () => {
    // Everybody rebuilds old jobs with this. Another wording has to be a new form beside it.
    expect(sha256(jobText(source, code))).toBe("sha256:e89a7f43c1c3a3a22cc96a300c5b7bb4a2ab37957dc9cf122fff777cd3e73139");
  });
  it("cuts code into whole lines, once each, that fit the model's window", () => {
    const cut = pieces(code);
    expect(cut.length).toBeGreaterThan(3);
    expect(cut[0][0]).toBe(1);
    expect(cut.at(-1)[1]).toBe(900);
    cut.slice(1).forEach(([first], i) => expect(first).toBe(cut[i][1] + 1));
    for (const [first, last] of cut) expect(size(code.split("\n").slice(first - 1, last).join("\n"))).toBeLessThanOrEqual(MOST);
    // Between functions where it can.
    for (const [, last] of cut.slice(0, -1)) expect(last % 9).toBe(0);
    expect(pieces("x")).toEqual([]);
    expect(pieces("1 ".repeat(9_000))).toEqual([]);
  });
  it("takes no code that speaks to the model in its own marks", () => {
    for (const mark of ["<|end|>", "```", "\0"]) expect(jobText({ ...source, lines: [1, 2] }, `a\n${mark}`)).toBe(null);
  });
  it("comes from source files, not from tests or bundled code", () => {
    const folder = mkdtempSync(join(tmpdir(), "why-desk-"));
    try {
      for (const file of ["src/Vault.sol", "test/Vault.sol", "node_modules/a/b.ts", "src/VaultTest.sol", "src/a.t.sol", "README.md", "lib/x/y.sol"]) {
        mkdirSync(join(folder, file, ".."), { recursive: true });
        writeFileSync(join(folder, file), code);
      }
      const jobs = jobsIn(folder, "example/project", source.commit);
      expect(new Set(jobs.map((job) => job.source.path))).toEqual(new Set(["src/Vault.sol"]));
      expect(jobs.length).toBe(pieces(code).length * QUESTIONS.length);
      expect(new Set(jobs.map((job) => job.text)).size).toBe(jobs.length);
      for (const job of jobs) expect(jobText(job.source, code)).toBe(job.text);
    } finally {
      rmSync(folder, { recursive: true });
    }
  });
});

// The same model and the same cases as in src-tauri/src/desk.rs. Both have to agree.
describe("reading an answer again", () => {
  // Always writes `best`, with "dog " as a close second choice, and has room for 3,000 letters.
  const model = (best) => {
    let asked = 0;
    return async (prompt, _tokens, _best, seed = 0) => {
      if (++asked > 100) throw new Error("goes on for ever");
      if (Buffer.byteLength(prompt) > 3_000) return null;
      const rest = Buffer.from(best).subarray(Buffer.byteLength(prompt) - 4).toString();
      const piece = (token, logprob) => ({ token, bytes: [...Buffer.from(token)], logprob });
      const logprobs = (rest.match(/[^ ]* |[^ ]+$/g) ?? []).map((token) => ({
        ...piece(token, -0.1),
        top_logprobs: [piece(token, -0.1), piece("dog ", -0.6), piece("", -4.1)],
      }));
      // Asked for any piece where it ends, it writes "now" at the second try.
      if (seed === 1) return { done_reason: "stop" };
      if (seed) return { logprobs: [{ ...piece("now", -1.3), top_logprobs: [piece("", -0.1), piece("now", -1.3)] }] };
      return { done_reason: "stop", logprobs };
    };
  };
  const found = async (text, ended = "stop") => {
    const answer = { text, pieces: (text.match(/[^ ]* |[^ ]+$/g) ?? []).map((p) => p.length), ended };
    const { same, misses, end } = await recheck(model("the cat sat here"), "job:", answer);
    const round = (gap) => Math.round(gap * 100) / 100;
    return [same, misses.map(([place, gap]) => [place, round(gap)]), round(end)];
  };

  it("notes every place where the model would have written something else", async () => {
    expect(await found("the cat sat here")).toEqual([4, [], 0]);
    expect(await found("the dog sat here")).toEqual([3, [[1, 0.5]], 0]);
    expect(await found("the fox sat here")).toEqual([3, [[1, 99]], 0]);
    expect(await found("the cat ")).toEqual([2, [], 4]);
    expect(await found("the cat ", "length")).toEqual([2, [], 0]);
    expect(await found("the cat sat here", "length")).toEqual([4, [], 0]);
    expect(await found("the cat sat here now")).toEqual([3, [[3, 99], [4, 1.2]], 0]);
  });
  it("does not read nonsense to its end", async () => {
    const [same, misses, end] = await found("no ".repeat(700), "length");
    expect([same, misses.length, end]).toEqual([0, 5, 99]);
    expect(await found(`${"x".repeat(3_000)} end`)).toEqual([0, [[0, 99]], 99]);
    await expect(recheck(model(""), "job:".repeat(1_000), { text: "x", pieces: [1], ended: "stop" })).rejects.toThrow();
  });
});
