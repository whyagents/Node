//! Paid work: the record keeper hands out the job, the agreed AI model on this
//! computer answers it, and the signed answer goes back to the keeper alone.
//!
//! The keeper has a random share of all answers checked again by its reference
//! computers. On those, the same code reads somebody else's answer instead.
//! The keeper's side is in `keeper/src/desk.rs`.

use std::{future::Future, time::Duration};

use libp2p::identity::Keypair;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::{
    atp::{agent_id, sign_canonical},
    audit_labor::sha256_ref,
    audit_runtime::ollama_endpoint,
    events::EventSink,
    store::ATP_STORE_TESTNET_ID as NETWORK_ID,
};

/// Off until the day the owner opens paid work. While it is off, this file does nothing.
pub const OPEN: bool = false;
const DESK_URL: &str = "https://cyphes-atp-network.fly.dev/desk";
const ANSWER_TIME_LIMIT: Duration = Duration::from_secs(15 * 60);
/// Waiting times before a finished answer is sent again.
const SEND_AGAIN: [u64; 4] = [2, 10, 30, 60];

/// What came of asking the keeper once.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind", content = "detail")]
pub enum Turn {
    /// The desk is not open. The app works as before.
    Closed,
    /// Nothing to do right now, and why.
    Waiting(String),
    Answered,
    Checked,
}

/// The agreed model, as the keeper names it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Model {
    name: String,
    digest: String,
    window: u32,
    answer_tokens: u32,
}

impl Model {
    /// The model writes at temperature 0 with everything pinned that changes its words.
    fn request(&self, prompt: &str, tokens: u32, best: u32) -> Value {
        json!({
            "model": self.name, "prompt": prompt, "raw": true, "stream": false,
            "logprobs": true, "top_logprobs": best,
            // A text that does not fit is an error, never cut.
            "truncate": false, "shift": false,
            "options": {
                "temperature": 0, "repeat_penalty": 1, "seed": 0,
                "num_ctx": self.window, "num_predict": tokens,
            },
        })
    }
}

#[derive(Debug, Deserialize)]
struct Reply {
    #[serde(default)]
    response: String,
    #[serde(default)]
    done_reason: String,
    #[serde(default)]
    eval_count: u64,
    #[serde(default)]
    eval_duration: u64,
    #[serde(default)]
    logprobs: Vec<Piece>,
}

/// A piece of text as the model writes it, and how likely it was.
#[derive(Debug, Clone, Default, Deserialize)]
struct Piece {
    #[serde(default)]
    bytes: Option<Vec<u8>>,
    logprob: f64,
    #[serde(default)]
    top_logprobs: Vec<Piece>,
}

impl Piece {
    fn bytes(&self) -> &[u8] {
        self.bytes.as_deref().unwrap_or_default()
    }
}

/// Ask the keeper for something to do, and do it.
pub async fn turn(key: &Keypair, events: &EventSink) -> Result<Turn, String> {
    if !OPEN {
        return Ok(Turn::Closed);
    }
    let http = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(10))
        .timeout(ANSWER_TIME_LIMIT)
        .build()
        .map_err(|error| error.to_string())?;
    // First the agreed model, so that nobody takes a job this computer cannot do.
    // A keeper that is not reachable, or does not know the desk yet, stops nothing else.
    let Ok(mut reply) = send(&http, key, json!({ "what": "next" })).await else {
        return Ok(Turn::Closed);
    };
    let mut model = None;
    if reply["say"] == "model" {
        let mut agreed: Model = serde_json::from_value(reply["model"].clone())
            .map_err(|_| "The keeper’s answer is not complete.".to_string())?;
        agreed.name = match installed(&http, &agreed).await {
            Ok(name) => name,
            Err(why) => return Ok(Turn::Waiting(why)),
        };
        reply = send(
            &http,
            key,
            json!({ "what": "next", "model": agreed.digest }),
        )
        .await?;
        model = Some(agreed);
    }
    let work = match (reply["say"].as_str().unwrap_or(""), model) {
        ("closed", _) => return Ok(Turn::Closed),
        ("wait", _) => {
            return Ok(Turn::Waiting(
                reply["reason"].as_str().unwrap_or("").to_string(),
            ))
        }
        (work @ ("job" | "recheck"), Some(model)) => (work, model),
        _ => return Err(refusal(&reply)),
    };
    let (work, model) = work;
    let (id, prompt) = (
        reply["job"]["id"].as_str().unwrap_or(""),
        reply["job"]["text"].as_str().unwrap_or(""),
    );
    if sha256_ref(prompt.as_bytes()) != id {
        return Err("The keeper’s job arrived damaged.".to_string());
    }
    let show = |phase: &str, progress: u8, speed: Option<f64>| {
        let _ = events.emit(
            "audit:runtime_progress",
            json!({
                "campaignId": "desk", "workUnitId": id, "phase": phase, "progress": progress,
                "tokensPerSecond": speed,
            }),
        );
    };
    show(
        if work == "job" {
            "Running local model"
        } else {
            "Checking an answer"
        },
        40,
        None,
    );
    let done = if work == "job" {
        answer(&http, key, &model, id, prompt).await
    } else {
        check(&http, key, &model, &reply["answer"], prompt).await
    };
    // The last event ends the review on screen, also when it failed.
    show(
        if done.is_ok() { "Complete" } else { "Failed" },
        100,
        done.as_ref().ok().and_then(|(_, speed)| *speed),
    );
    done.map(|(turn, _)| turn)
}

async fn answer(
    http: &reqwest::Client,
    key: &Keypair,
    model: &Model,
    job: &str,
    prompt: &str,
) -> Result<(Turn, Option<f64>), String> {
    let reply = ask(http, &model.request(prompt, model.answer_tokens, 0))
        .await?
        .ok_or("The AI does not take a job of this length.")?;
    if reply.response.trim().is_empty() {
        return Err("The AI gave an empty answer.".to_string());
    }
    let written = Written {
        pieces: reply.logprobs.iter().map(|one| one.bytes().len()).collect(),
        text: reply.response,
        ended: reply.done_reason,
    };
    if written.pieces.iter().sum::<usize>() != written.text.len() {
        return Err("The AI’s answer arrived damaged.".to_string());
    }
    let speed = (reply.eval_duration > 0)
        .then(|| reply.eval_count as f64 / (reply.eval_duration as f64 / 1e9));
    deliver(
        http,
        key,
        json!({
            "what": "answer", "job": job,
            "text": written.text, "pieces": written.pieces, "ended": written.ended,
        }),
    )
    .await?;
    Ok((Turn::Answered, speed))
}

async fn check(
    http: &reqwest::Client,
    key: &Keypair,
    model: &Model,
    answer: &Value,
    prompt: &str,
) -> Result<(Turn, Option<f64>), String> {
    let written: Written = serde_json::from_value(answer.clone())
        .map_err(|_| "The keeper’s job is not complete.".to_string())?;
    let found = read_along(prompt, &written, |prompt, seed| async move {
        let mut request = model.request(&prompt, if seed == 0 { AT_A_TIME } else { 1 }, 20);
        if seed > 0 {
            // Instead of the likeliest piece, any of the 20 best. The likelihoods stay the same.
            for (option, value) in [
                ("temperature", 100),
                ("top_k", 20),
                ("top_p", 1),
                ("min_p", 0),
            ] {
                request["options"][option] = json!(value);
            }
            request["options"]["seed"] = json!(seed);
        }
        ask(http, &request).await
    })
    .await?;
    deliver(
        http,
        key,
        json!({ "what": "recheck", "answer": answer["id"], "found": found }),
    )
    .await?;
    Ok((Turn::Checked, None))
}

/// Pieces asked for at a time. After a miss the rest is thrown away.
const AT_A_TIME: u32 = 24;
/// Written instead of the difference when the piece is not among the model's 20 best.
const NOT_AMONG_THEM: f64 = 99.0;
/// So many clear misses, or misses of any size, are more than the keeper ever allows
/// (`rules.rs`). Reading on would only cost time, and somebody could send nonsense to waste it.
const ENOUGH_CLEAR: usize = 5;
const ENOUGH: usize = 60;
const CLEAR: f64 = 3.0;
/// How often to ask for any piece but the end.
const TRIES: u32 = 5;

/// An answer: its text, the length in bytes of every piece the model wrote, and whether
/// it ended by itself ("stop") or reached the limit ("length").
#[derive(Debug, Clone, Deserialize)]
struct Written {
    text: String,
    pieces: Vec<usize>,
    ended: String,
}

/// What reading an answer with the agreed model showed. The keeper judges it (`rules.rs`,
/// where every field is explained).
#[derive(Debug, PartialEq, Serialize)]
struct Found {
    same: u32,
    misses: Vec<(usize, f64)>,
    end: f64,
}

/// How much likelier the model's own choice was than `to` at this place.
fn gap(step: &Piece, to: &[u8]) -> f64 {
    let known = step.top_logprobs.iter().find(|one| one.bytes() == to);
    known.map_or(NOT_AMONG_THEM, |known| {
        step.top_logprobs[0].logprob - known.logprob
    })
}

/// Read an answer along with the model, and note where the model would have written
/// something else. `desk/recheck.mjs` does the same for anybody who wants to look.
/// `ask` gets a text to go on from, and 0, or a seed to write any of the 20 best pieces.
async fn read_along<A, F>(job: &str, answer: &Written, ask: A) -> Result<Found, String>
where
    A: Fn(String, u32) -> F,
    F: Future<Output = Result<Option<Reply>, String>>,
{
    // Where every piece begins, and where the last one ends.
    let mut starts = vec![0usize];
    for piece in &answer.pieces {
        let end = starts[starts.len() - 1].saturating_add(*piece);
        if !answer.text.is_char_boundary(end) {
            return Err("The keeper’s job arrived damaged.".to_string());
        }
        starts.push(end);
    }
    let last = answer.pieces.len();
    if starts[last] != answer.text.len() {
        return Err("The keeper’s job arrived damaged.".to_string());
    }
    let (mut next, mut same) = (0, 0);
    let mut misses: Vec<(usize, f64)> = vec![];
    let end = 'reading: loop {
        let clear = misses.iter().filter(|(_, gap)| *gap > CLEAR).count();
        if clear >= ENOUGH_CLEAR || misses.len() >= ENOUGH {
            break NOT_AMONG_THEM;
        }
        let so_far = format!("{job}{}", &answer.text[..starts[next]]);
        let Some(reply) = ask(so_far.clone(), 0).await? else {
            if next == 0 {
                return Err("The AI does not take a job of this length.".to_string());
            }
            // Every job leaves room for an answer. One that does not fit is not from this model.
            break NOT_AMONG_THEM;
        };
        let mut missed = false;
        for step in &reply.logprobs {
            if next == last {
                // The model goes on where the answer ends. Its end mark has no text.
                break 'reading if answer.ended == "length" {
                    0.0
                } else {
                    gap(step, b"")
                };
            }
            let written = &answer.text.as_bytes()[starts[next]..starts[next + 1]];
            missed = written != step.bytes();
            if missed {
                misses.push((next, gap(step, written)));
            } else {
                same += 1;
            }
            next += 1;
            if missed {
                break;
            }
        }
        if missed || reply.done_reason != "stop" {
            continue;
        }
        // The model ends by itself here.
        if next == last {
            break 0.0;
        }
        // The answer goes on. How close that was, Ollama tells only for a piece that has text.
        let mut far = NOT_AMONG_THEM;
        for seed in 1..=TRIES {
            let reply = ask(so_far.clone(), seed).await?;
            if let Some(step) = reply.as_ref().and_then(|reply| reply.logprobs.first()) {
                far = gap(
                    step,
                    &answer.text.as_bytes()[starts[next]..starts[next + 1]],
                );
                break;
            }
        }
        misses.push((next, far));
        next += 1;
    };
    Ok(Found { same, misses, end })
}

/// The name under which this computer's Ollama has the agreed model.
async fn installed(http: &reqwest::Client, model: &Model) -> Result<String, String> {
    let list = http
        .get(format!("{}/api/tags", ollama_endpoint()))
        .timeout(Duration::from_secs(10))
        .send()
        .await
        .map_err(|_| "Paid work runs in Ollama. Open Ollama on this computer.".to_string())?
        .json::<Value>()
        .await
        .map_err(|error| error.to_string())?;
    find(&list, &model.digest).ok_or_else(|| {
        format!(
            "Paid work runs on one agreed AI model. Install {} in Ollama to take part.",
            model.name.trim_end_matches(":latest")
        )
    })
}

fn find(list: &Value, digest: &str) -> Option<String> {
    list["models"]
        .as_array()?
        .iter()
        .find(|model| model["digest"] == digest)?["name"]
        .as_str()
        .map(str::to_string)
}

/// Ask the AI. Gives nothing when the text is too long for the model.
async fn ask(http: &reqwest::Client, request: &Value) -> Result<Option<Reply>, String> {
    let reply = http
        .post(format!("{}/api/generate", ollama_endpoint()))
        .json(request)
        .send()
        .await
        .map_err(|error| format!("The AI did not answer: {error}"))?;
    if reply.status() == reqwest::StatusCode::BAD_REQUEST {
        return Ok(None);
    }
    let reply: Reply = reply
        .error_for_status()
        .map_err(|error| format!("The AI did not answer: {error}"))?
        .json()
        .await
        .map_err(|error| format!("The AI’s answer broke off: {error}"))?;
    // Older versions leave out how likely every piece was.
    if reply.logprobs.is_empty() && !(reply.response.is_empty() && reply.done_reason == "stop") {
        return Err("Paid work needs a newer Ollama. Update it on this computer.".to_string());
    }
    Ok(Some(reply))
}

/// Finished work is worth more than one try.
async fn deliver(http: &reqwest::Client, key: &Keypair, message: Value) -> Result<(), String> {
    let mut again = SEND_AGAIN.iter();
    loop {
        match send(http, key, message.clone()).await {
            Ok(reply) if reply["say"] == "thanks" => return Ok(()),
            Ok(reply) => return Err(refusal(&reply)),
            Err(error) => match again.next() {
                Some(seconds) => tokio::time::sleep(Duration::from_secs(*seconds)).await,
                None => return Err(error),
            },
        }
    }
}

fn refusal(reply: &Value) -> String {
    format!(
        "The record keeper did not take this: {}.",
        reply["reason"].as_str().unwrap_or("no reason given")
    )
}

fn signed(key: &Keypair, mut message: Value) -> Result<Value, String> {
    message["network"] = json!(NETWORK_ID);
    message["computer"] = json!(agent_id(&key.public()));
    let signature = sign_canonical(key, &message)?;
    message["signature"] = json!(signature);
    Ok(message)
}

async fn send(http: &reqwest::Client, key: &Keypair, message: Value) -> Result<Value, String> {
    http.post(DESK_URL)
        .timeout(Duration::from_secs(20))
        .json(&signed(key, message)?)
        .send()
        .await
        .and_then(|reply| reply.error_for_status())
        .map_err(|error| format!("The record keeper is not reachable: {error}"))?
        .json()
        .await
        .map_err(|error| format!("The record keeper’s answer broke off: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    /// A model that always writes `best`, with "dog " as a close second choice everywhere,
    /// and has no room for more than 3,000 letters.
    fn model(
        best: &'static str,
    ) -> impl Fn(String, u32) -> std::future::Ready<Result<Option<Reply>, String>> {
        let asked = RefCell::new(0);
        move |prompt: String, seed: u32| {
            *asked.borrow_mut() += 1;
            assert!(*asked.borrow() < 100, "goes on for ever");
            if prompt.len() > 3_000 {
                return std::future::ready(Ok(None));
            }
            let so_far = prompt.strip_prefix("job:").unwrap().len();
            let piece = |text: &str, logprob| Piece {
                bytes: Some(text.as_bytes().to_vec()),
                logprob,
                top_logprobs: vec![],
            };
            let logprobs = best
                .get(so_far..)
                .unwrap_or("")
                .split_inclusive(' ')
                .map(|text| Piece {
                    top_logprobs: vec![piece(text, -0.1), piece("dog ", -0.6), piece("", -4.1)],
                    ..piece(text, -0.1)
                })
                .collect();
            // Asked for any piece where it ends, it writes "now" at the second try.
            let logprobs = match seed {
                0 => logprobs,
                1 => vec![],
                _ => vec![Piece {
                    top_logprobs: vec![piece("", -0.1), piece("now", -1.3)],
                    ..piece("now", -1.3)
                }],
            };
            std::future::ready(Ok(Some(Reply {
                response: String::new(),
                done_reason: "stop".to_string(),
                eval_count: 0,
                eval_duration: 0,
                logprobs,
            })))
        }
    }

    async fn found(answer: &str, ended: &str) -> (u32, Vec<(usize, f64)>, f64) {
        let answer = Written {
            text: answer.to_string(),
            pieces: answer.split_inclusive(' ').map(str::len).collect(),
            ended: ended.to_string(),
        };
        let found = read_along("job:", &answer, model("the cat sat here"))
            .await
            .unwrap();
        let round = |gap: f64| (gap * 100.0).round() / 100.0;
        let misses = found
            .misses
            .iter()
            .map(|(place, gap)| (*place, round(*gap)))
            .collect();
        (found.same, misses, round(found.end))
    }

    // The same cases as in desk/desk.test.mjs. Both have to agree.
    #[tokio::test]
    async fn an_answer_is_read_along_with_the_model() {
        assert_eq!(found("the cat sat here", "stop").await, (4, vec![], 0.0));
        // A close second choice is a small miss, a foreign word a large one.
        assert_eq!(
            found("the dog sat here", "stop").await,
            (3, vec![(1, 0.5)], 0.0)
        );
        assert_eq!(
            found("the fox sat here", "stop").await,
            (3, vec![(1, 99.0)], 0.0)
        );
        // Stopping where the model would have gone on.
        assert_eq!(found("the cat ", "stop").await, (2, vec![], 4.0));
        assert_eq!(found("the cat ", "length").await, (2, vec![], 0.0));
        // Going on where the model would have stopped.
        assert_eq!(found("the cat sat here", "length").await, (4, vec![], 0.0));
        assert_eq!(
            found("the cat sat here now", "stop").await,
            (3, vec![(3, 99.0), (4, 1.2)], 0.0)
        );
    }

    #[tokio::test]
    async fn nonsense_is_not_read_to_its_end() {
        let (same, misses, end) = found(&"no ".repeat(700), "length").await;
        assert_eq!((same, misses.len(), end), (0, ENOUGH_CLEAR, 99.0));
        // Nor is a coin flip, piece for piece, that comes close to nothing for ever.
        let answer = Written {
            text: "dog ".repeat(700),
            pieces: vec![4; 700],
            ended: "length".into(),
        };
        let coin = read_along("job:", &answer, |prompt, _| {
            let step = Piece {
                bytes: Some(b"cat ".to_vec()),
                logprob: -0.1,
                top_logprobs: vec![],
            };
            let second = Piece {
                bytes: Some(b"dog ".to_vec()),
                logprob: -0.6,
                top_logprobs: vec![],
            };
            assert!(prompt.len() < 1_000);
            std::future::ready(Ok(Some(Reply {
                response: String::new(),
                done_reason: "length".to_string(),
                eval_count: 0,
                eval_duration: 0,
                logprobs: vec![Piece {
                    top_logprobs: vec![step.clone(), second],
                    ..step
                }],
            })))
        });
        assert_eq!(coin.await.unwrap().misses.len(), ENOUGH);
        // Too long to go on after its first piece.
        let long = format!("{} end", "x".repeat(3_000));
        assert_eq!(found(&long, "stop").await, (0, vec![(0, 99.0)], 99.0));
        // But a job the model never had room for says nothing about the answer.
        let answer = Written {
            text: "x".into(),
            pieces: vec![1],
            ended: "stop".into(),
        };
        assert!(read_along(&"job:".repeat(1_000), &answer, model(""))
            .await
            .is_err());
    }

    #[tokio::test]
    async fn pieces_that_do_not_fit_the_text_are_not_read() {
        for pieces in [
            vec![1, 1, 4],
            vec![2, 3],
            vec![2, 5],
            vec![2, 4, 1],
            vec![usize::MAX, 7],
        ] {
            let answer = Written {
                text: "é cat".into(),
                pieces,
                ended: "stop".into(),
            };
            assert!(
                read_along("job:", &answer, model("")).await.is_err(),
                "{answer:?}"
            );
        }
    }

    #[test]
    fn only_the_very_same_model_file_counts() {
        let list = json!({ "models": [
            { "name": "phi4-mini:latest", "digest": "other" }, { "name": "mine", "digest": "agreed" }] });
        assert_eq!(find(&list, "agreed").as_deref(), Some("mine"));
        assert_eq!(find(&list, "none"), None);
    }

    #[tokio::test]
    async fn nothing_happens_while_paid_work_is_off() {
        assert!(!OPEN, "opening paid work is the owner's decision");
        let turn = turn(&Keypair::generate_ed25519(), &EventSink::headless()).await;
        assert_eq!(turn, Ok(Turn::Closed));
    }
}
