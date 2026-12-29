#!/usr/bin/env node
// Turns public code into jobs for the keeper's desk.
//
//   node make-jobs.mjs jobs.ndjson [how many projects, starting at which]
//
// It reads the job list, downloads each project once at its present commit, cuts the
// source files into pieces, and writes one job per piece and question. The keeper
// takes the file with `why-keeper add-jobs jobs.ndjson` and skips code it had before,
// also when it changed a little. Needs Node 20, git and tar, and no key: it reads public code only.
import { execFileSync } from "node:child_process";
import { appendFileSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, relative } from "node:path";
import { jobText, pieces, QUESTIONS } from "./text.mjs";

const CODE = /\.(sol|vy|rs|go|move|cairo|ts|py)$/;
const NOT_REVIEWED = /(^|\/)(tests?|mocks?|node_modules|vendor|lib|examples?|scripts?|fuzz\w*|target|dist|build|\.\w+)(\/|$)|\.(t|s|test|spec|d)\.\w+$|_test\.go$|Mock|Test/i;
const LARGEST_FILE = 400_000;

const filesIn = (folder) =>
  readdirSync(folder, { withFileTypes: true }).flatMap((entry) =>
    entry.isDirectory() ? filesIn(join(folder, entry.name)) : entry.isFile() ? [join(folder, entry.name)] : [],
  );

/// Every job in a downloaded project.
export function jobsIn(folder, repository, commit) {
  const jobs = [];
  for (const file of filesIn(folder).sort()) {
    const path = relative(folder, file).replaceAll("\\", "/");
    if (!CODE.test(path) || NOT_REVIEWED.test(path) || statSync(file).size > LARGEST_FILE) continue;
    const code = readFileSync(file, "utf8");
    if (code.includes("\ufffd")) continue; // not text
    for (const lines of pieces(code))
      for (const question of QUESTIONS.keys()) {
        const source = { repository, commit, path, lines, question };
        const text = jobText(source, code);
        if (text) jobs.push({ source, text });
      }
  }
  return jobs;
}

async function main([out, count = "10", start = "0"]) {
  if (!out) throw new Error("say which file to write");
  const list = JSON.parse(readFileSync(new URL("../protocol/targets/guardian-target-index.json", import.meta.url)));
  const all = [...new Set(list.targets.flatMap((t) => t.repoUrls ?? [t.repoUrl]))];
  writeFileSync(out, "");
  let total = 0;
  for (const url of all.slice(Number(start), Number(start) + Number(count))) {
    const repository = url.replace("https://github.com/", "").replace(/\/$/, "");
    const folder = mkdtempSync(join(tmpdir(), "why-jobs-"));
    try {
      if (!/^[\w.-]+\/[\w.-]+$/.test(repository)) throw new Error("not a project on GitHub");
      const commit = execFileSync("git", ["ls-remote", `https://github.com/${repository}`, "HEAD"], { encoding: "utf8", timeout: 30_000 }).slice(0, 40);
      if (!/^[0-9a-f]{40}$/.test(commit)) throw new Error("no commit");
      const response = await fetch(`https://codeload.github.com/${repository}/tar.gz/${commit}`, { signal: AbortSignal.timeout(120_000) });
      if (!response.ok) throw new Error(`download answered ${response.status}`);
      const archive = join(folder, "code.tar.gz");
      writeFileSync(archive, Buffer.from(await response.arrayBuffer()));
      execFileSync("tar", ["-xzf", archive, "-C", folder]);
      const [top] = readdirSync(folder, { withFileTypes: true }).filter((entry) => entry.isDirectory());
      const jobs = jobsIn(join(folder, top.name), repository, commit);
      if (jobs.length) appendFileSync(out, jobs.map((job) => JSON.stringify(job) + "\n").join(""));
      total += jobs.length;
      console.log(`${repository}: ${jobs.length} jobs`);
    } catch (error) {
      console.log(`${repository}: left out (${String(error.message).split("\n")[0]})`);
    } finally {
      rmSync(folder, { recursive: true, force: true });
    }
  }
  console.log(`${total} jobs in ${out}`);
}

if (import.meta.main ?? process.argv[1]?.endsWith("make-jobs.mjs"))
  main(process.argv.slice(2)).catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
