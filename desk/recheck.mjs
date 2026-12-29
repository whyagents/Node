// Reads somebody else's answer with the agreed model, and notes every place where the
// model would have written something else. The app does the same (src-tauri/src/desk.rs).
//
// The model writes at temperature 0, so an honest answer is what it would write here
// too, except where two words were almost equally likely: computers round differently.

/// Everything that changes the model's words is pinned.
export const request = (model, prompt, tokens) => ({
  model: model.name, prompt, raw: true, stream: false, logprobs: true,
  truncate: false, shift: false, // a text that does not fit is an error, never cut
  options: { temperature: 0, repeat_penalty: 1, seed: 0, num_ctx: model.window, num_predict: tokens },
});

/// Instead of the likeliest piece, any of the 20 best. The likelihoods stay the same.
const ANY = { temperature: 100, top_k: 20, top_p: 1, min_p: 0 };

/// Ask an Ollama. With `best`, it also names so many likely pieces for every place, and
/// with a `seed` it writes any of them. Gives nothing when the text is too long for the model.
export const asking = (address, model, more = {}) => async (prompt, tokens, best = 0, seed = 0) => {
  const body = { ...request(model, prompt, tokens), top_logprobs: best };
  Object.assign(body.options, more, seed ? { ...ANY, seed } : {});
  const answer = await fetch(`${address}/api/generate`, { method: "POST", body: JSON.stringify(body) });
  if (answer.status === 400) return null;
  const reply = await answer.json();
  if (reply.error) throw new Error(reply.error);
  if (!reply.logprobs && (reply.response || reply.done_reason !== "stop"))
    throw new Error("Update Ollama: it does not say how likely its words are.");
  return reply;
};

/// A piece of text as the model writes it.
export const bytes = (piece) => Buffer.from(piece.bytes ?? piece.token ?? "");

// Pieces asked for at a time. After a miss the rest is thrown away.
const AT_A_TIME = 24;
// Written instead of the difference when the piece is not among the model's 20 best.
const NOT_AMONG_THEM = 99;
// So many clear misses, or misses of any size, are more than the keeper ever allows
// (rules.rs). Reading on would only cost time, and somebody could send nonsense to waste it.
const ENOUGH_CLEAR = 5;
const ENOUGH = 60;
const CLEAR = 3;
// How often to ask for any piece but the end.
const TRIES = 5;

/// How much likelier the model's own choice was than `to` at this place.
function gap(step, to) {
  const known = step.top_logprobs.find((one) => bytes(one).equals(to));
  return known ? step.top_logprobs[0].logprob - known.logprob : NOT_AMONG_THEM;
}

/// `answer` is { text, pieces: [length in bytes of each], ended }. Gives
///   same    how many pieces the model would have written just so
///   misses  [which piece, how much likelier the model's own choice was] for the others
///   end     how much likelier it was to go on where the answer ends
export async function recheck(ask, job, answer) {
  const text = Buffer.from(answer.text);
  const misses = [];
  let [same, next, at] = [0, 0, 0];
  const done = (end) => ({ same, misses, end });
  for (;;) {
    if (misses.length >= ENOUGH || misses.filter(([, far]) => far > CLEAR).length >= ENOUGH_CLEAR)
      return done(NOT_AMONG_THEM);
    const reply = await ask(job + text.subarray(0, at).toString(), AT_A_TIME, 20);
    if (!reply) {
      if (next === 0) throw new Error("Ollama does not take this job");
      // Every job leaves room for an answer. One that does not fit is not from this model.
      return done(NOT_AMONG_THEM);
    }
    let missed = false;
    for (const step of reply.logprobs ?? []) {
      if (next === answer.pieces.length) {
        // The model goes on where the answer ends. Its end mark has no text.
        return done(answer.ended === "length" ? 0 : gap(step, Buffer.alloc(0)));
      }
      const written = text.subarray(at, at + answer.pieces[next]);
      missed = !written.equals(bytes(step));
      if (missed) misses.push([next, gap(step, written)]);
      else same++;
      at += answer.pieces[next++];
      if (missed) break;
    }
    if (missed || reply.done_reason !== "stop") continue;
    // The model ends by itself here.
    if (next === answer.pieces.length) return done(0);
    // The answer goes on. How close that was, Ollama tells only for a piece that has text.
    const written = text.subarray(at, at + answer.pieces[next]);
    let step;
    for (let seed = 1; !step && seed <= TRIES; seed++)
      step = (await ask(job + text.subarray(0, at).toString(), 1, 20, seed))?.logprobs?.[0];
    misses.push([next++, step ? gap(step, written) : NOT_AMONG_THEM]);
    at += written.length;
  }
}
