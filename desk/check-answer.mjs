#!/usr/bin/env node
// Checks one settled answer from outside: that the computer signed it, that the job came
// from public code, and that the agreed AI model really writes this answer.
//
//   node check-answer.mjs <answer id> [address of your Ollama]
//
// The id is the `result` of a payment, see <https://cyphes-atp-network.fly.dev/payments>.
// It needs Node 20 and Ollama with the agreed model. Its judgement is the keeper's own
// rule (keeper/src/rules.rs), read by your computer instead of theirs.
import { COUNT_URL, get, NotValid, oneLine, signedBy, sorted } from "../keeper/record.mjs";
import { asking, recheck } from "./recheck.mjs";
import { jobText, sha256 } from "./text.mjs";

async function main([id, ollama = "http://127.0.0.1:11434"]) {
  if (!id) throw new Error("say which answer");
  const evidence = await get(process.env.COUNT_URL ?? COUNT_URL, `/evidence?result=${encodeURIComponent(id)}`);
  const { answer, source, model, rechecks } = evidence;
  if (!answer) throw new Error("this is not an answer to one of the keeper's jobs");
  if (sha256(JSON.stringify(sorted(answer))) !== id) throw new NotValid("the answer is not the one that was asked for");
  if (!signedBy(answer.computer, answer)) throw new NotValid("the computer did not sign this answer");
  for (const one of rechecks)
    if (!signedBy(one.computer, one) || one.answer !== id) throw new NotValid("a re-check is not signed");
  console.log(`Signed by ${answer.computer}. It is ${evidence.state}. Reference computers that read it again: ${rechecks.length}.`);

  const { repository, commit, path } = source;
  const file = await fetch(`https://raw.githubusercontent.com/${repository}/${commit}/${path.split("/").map(encodeURIComponent).join("/")}`);
  if (!file.ok) throw new Error(`the code is not there any more (${file.status})`);
  const job = jobText(source, await file.text());
  if (!job || sha256(job) !== answer.job) throw new NotValid("the job is not the public code it names");
  console.log(`The job is ${repository}, ${path}, lines ${source.lines.join(" to ")}, question ${source.question + 1}.`);

  const { models } = await get(ollama, "/api/tags");
  const mine = models.find((one) => one.digest === model.digest);
  if (!mine) throw new Error(`your Ollama does not have ${model.name} (${model.digest.slice(0, 12)})`);
  const found = await recheck(asking(ollama, { ...model, name: mine.name }), job, answer);
  // The same numbers as in keeper/src/rules.rs.
  const far = found.misses.filter(([, gap]) => gap > 2).length;
  const most = 5 + Math.floor((answer.pieces.length * 6) / 100);
  console.log(`Your computer would have written ${found.same} of ${answer.pieces.length} pieces just so.`);
  console.log(`${found.misses.length} differ, ${far} of them clearly.`);
  const why = [
    far > 0 && "a clear difference is one too many",
    found.misses.length > most && `more than ${most} differ`,
    found.end > 2 && "the model would not have ended there",
  ].filter(Boolean);
  console.log(why.length ? `Not genuine by the keeper's rule: ${why.join(", ")}.` : "Genuine by the keeper's rule.");
}

main(process.argv.slice(2)).catch((error) => {
  console.error(`${error instanceof NotValid ? "NOT VALID" : "Not checked"}: ${oneLine(error.message)}`);
  process.exitCode = 1;
});
