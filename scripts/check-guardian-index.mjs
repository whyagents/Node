// Checks every entry of the job list against GitHub: the repository can be read,
// the named file or folder is there, and the app would read something from it.
//
//   GITHUB_TOKEN=... node scripts/check-guardian-index.mjs
//
// With the GitHub CLI signed in: GITHUB_TOKEN=$(gh auth token) node scripts/...
// It only reads. Run it before a release; repositories move their files.
import { readFileSync } from "node:fs";

const MAX_TREE_FILES = 20_000; // the same limits as src-tauri/src/audit_runtime.rs
const MAX_FILE_BYTES = 28_000;

const { targets } = JSON.parse(
  readFileSync(new URL("../protocol/targets/guardian-target-index.json", import.meta.url), "utf8"),
);
const headers = { accept: "application/vnd.github+json", "user-agent": "guardian-index-check" };
if (process.env.GITHUB_TOKEN) headers.authorization = `Bearer ${process.env.GITHUB_TOKEN}`;

const nameOf = (target) => target.repoUrl.replace("https://github.com/", "");

async function filesOf(name) {
  for (let attempt = 1; ; attempt += 1) {
    try {
      const response = await fetch(`https://api.github.com/repos/${name}/git/trees/HEAD?recursive=1`, { headers });
      if (response.status === 404) return null;
      if (!response.ok) throw new Error(`GitHub answered ${response.status}`);
      return (await response.json()).tree.filter((entry) => entry.type === "blob").slice(0, MAX_TREE_FILES);
    } catch (error) {
      if (attempt === 3) throw new Error(`${name}: ${error.message}`);
      await new Promise((done) => setTimeout(done, 2_000 * attempt));
    }
  }
}

const names = [...new Set(targets.map(nameOf))];
const files = new Map();
const waiting = [...names];
await Promise.all(
  Array.from({ length: 8 }, async () => {
    for (let name = waiting.pop(); name; name = waiting.pop()) files.set(name, await filesOf(name));
  }),
);

const wrong = [];
const large = [];
for (const target of targets) {
  const found = files.get(nameOf(target));
  if (!found?.length) {
    wrong.push(`${target.targetId}: ${nameOf(target)} cannot be read`);
    continue;
  }
  for (const path of target.contractPaths) {
    const inside = found.filter((file) => file.path === path || file.path.startsWith(`${path}/`));
    if (!inside.length) wrong.push(`${target.targetId}: ${nameOf(target)} has no ${path}`);
    else if (inside.every((file) => file.size > MAX_FILE_BYTES)) large.push(`${target.targetId}: ${path}`);
  }
}

console.log(`${targets.length} entries, ${names.length} repositories, ${wrong.length} wrong`);
wrong.forEach((line) => console.log(`WRONG ${line}`));
if (large.length) {
  console.log(`${large.length} name a file above ${MAX_FILE_BYTES} bytes, which only small-window models read (cut):`);
  large.forEach((line) => console.log(`LARGE ${line}`));
}
process.exitCode = wrong.length ? 1 : 0;
