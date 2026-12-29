//! The job desk: the keeper hands out every job, holds the pay for a week, and has
//! a random share of the answers checked again by its own reference computers.
//!
//! Anybody may run as many computers as they like. What a computer cannot do is
//! know which of its answers will be checked, so an answer that did not come from
//! the agreed AI model costs more than it brings.
//!
//! Closed until the keeper is started with a date and with reference computers.

use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

use crate::{
    atp::{public_key_of, verify_canonical},
    audit_labor::sha256_ref,
    book::{rfc3339, text, Book},
    rules::{self, Recheck},
    wire::NETWORK_ID,
};

/// Stands before the answer's id where other payments name a check. No check may be called so.
pub const HELD: &str = "held:";
/// Flat pay for one job. All jobs are about the same size.
pub const JOB_CREDITS: u32 = 100;
/// How long an answer's pay is held.
pub const HOLD_MS: i64 = 7 * DAY_MS;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// A job that was not answered by then goes to another computer.
const JOB_MS: i64 = 30 * 60 * 1000;
/// A reference computer that took an answer to check has this long.
const LEASE_MS: i64 = 10 * 60 * 1000;
/// Nothing is paid before this many of a computer's answers were checked again and
/// found good. Until then every answer is checked, and after a failure it starts anew.
pub const TRIAL: i64 = 10;
/// The share never falls below this.
const LEAST_SHARE: f64 = 0.03;
/// Jobs that may be out with, or wait for a check from, computers still on trial.
/// Names cost nothing, so without this one person could take every job.
const MAX_ON_TRIAL: i64 = 300;
/// While an answer of a computer waits for its check, it can send so many more, or as many
/// as it had on hold before. Without a limit somebody could send hundreds of fakes before
/// the first failure is noticed, and gain by it.
const MAX_AHEAD: i64 = 20;
/// So many failed answers are kept for anybody to look at. Making them costs nothing.
const FAILED_KEPT: i64 = 5_000;
const MAX_ANSWER_BYTES: usize = 16 * 1024;
const MAX_JOB_BYTES: usize = 16 * 1024;

/// The agreed AI model. One for all, so that every answer can be checked.
pub const MODEL: &str = "phi4-mini:latest";
pub const MODEL_DIGEST: &str = "78fad5d182a7c33065e153a5f8ba210754207ba9d91973f57dffa7f487363753";
pub const WINDOW: u32 = 4096;
pub const ANSWER_TOKENS: u32 = 700;
/// The longest entry in the model's vocabulary, in bytes.
const LONGEST_PIECE: usize = 128;

pub struct Desk {
    /// From here on only the desk's jobs are paid.
    pub from_ms: i64,
    pub references: Vec<String>,
    pub failed_kept: i64,
    /// Between 0 and 1, different every time and known to nobody.
    pub draw: Box<dyn FnMut() -> f64 + Send>,
}

impl Desk {
    pub fn new(from_ms: i64, references: Vec<String>) -> Result<Self, String> {
        for (i, id) in references.iter().enumerate() {
            public_key_of(id).map_err(|error| format!("{id}: {error}"))?;
            if references[..i].contains(id) {
                return Err(format!("{id} is named twice"));
            }
        }
        // One reference computer alone never takes pay away.
        if references.len() < 2 {
            return Err("the job desk needs two reference computers".to_string());
        }
        Ok(Self {
            from_ms,
            references,
            failed_kept: FAILED_KEPT,
            draw: Box::new(by_chance),
        })
    }
}

/// From 0 up to 1. A few bits of a random UUID are always the same, but none of the first 48.
fn by_chance() -> f64 {
    (uuid::Uuid::new_v4().as_u128() >> 80) as f64 / (1u64 << 48) as f64
}

pub const TABLES: &str = "
    CREATE TABLE IF NOT EXISTS jobs (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        id TEXT NOT NULL UNIQUE,
        code INTEGER NOT NULL,
        question INTEGER NOT NULL,
        source TEXT NOT NULL,
        text TEXT,
        holder TEXT,
        handed INTEGER NOT NULL DEFAULT 0,
        until_ms INTEGER NOT NULL DEFAULT 0,
        answered INTEGER NOT NULL DEFAULT 0,
        UNIQUE (code, question));
    CREATE TABLE IF NOT EXISTS code_lines (line INTEGER PRIMARY KEY, code INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS jobs_open ON jobs(handed, seq, until_ms) WHERE answered = 0;
    CREATE INDEX IF NOT EXISTS jobs_holder ON jobs(holder) WHERE answered = 0;
    CREATE INDEX IF NOT EXISTS jobs_out ON jobs(until_ms) WHERE answered = 0;
    CREATE TABLE IF NOT EXISTS answers (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        id TEXT NOT NULL UNIQUE,
        job TEXT NOT NULL,
        computer TEXT NOT NULL,
        received_ms INTEGER NOT NULL,
        state TEXT NOT NULL CHECK (state IN ('held', 'paid', 'failed', 'lost')),
        recheck TEXT NOT NULL CHECK (recheck IN ('none', 'waiting', 'passed', 'failed')),
        trial INTEGER NOT NULL,
        handed INTEGER NOT NULL DEFAULT 0,
        decided INTEGER,
        json TEXT NOT NULL);
    CREATE UNIQUE INDEX IF NOT EXISTS answers_job ON answers(job) WHERE state != 'failed';
    CREATE INDEX IF NOT EXISTS answers_held ON answers(computer) WHERE state = 'held';
    CREATE INDEX IF NOT EXISTS answers_due ON answers(received_ms) WHERE state = 'held';
    CREATE INDEX IF NOT EXISTS answers_failed ON answers(seq) WHERE state = 'failed';
    CREATE INDEX IF NOT EXISTS answers_spoiled ON answers(job, computer) WHERE state = 'failed';
    CREATE INDEX IF NOT EXISTS answers_waiting ON answers(trial, handed, seq) WHERE recheck = 'waiting';
    CREATE INDEX IF NOT EXISTS answers_unchecked ON answers(computer, received_ms) WHERE recheck = 'waiting';
    CREATE INDEX IF NOT EXISTS answers_passed ON answers(computer, decided) WHERE recheck = 'passed';
    CREATE TABLE IF NOT EXISTS rechecks (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        answer TEXT NOT NULL,
        reference TEXT NOT NULL,
        passed INTEGER NOT NULL,
        received_ms INTEGER NOT NULL,
        json TEXT NOT NULL,
        UNIQUE (answer, reference));
    CREATE TABLE IF NOT EXISTS losses (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        computer TEXT NOT NULL,
        answer TEXT NOT NULL,
        decided INTEGER NOT NULL,
        answers INTEGER NOT NULL,
        at_ms INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS losses_computer ON losses(computer);";

/// What the keeper knows about a computer.
#[derive(Debug, PartialEq, Eq)]
pub struct Standing {
    pub held: i64,
    /// Found good since the last failure. Counted up to the length of the trial.
    pub passed: i64,
}

impl Standing {
    pub fn on_trial(&self) -> bool {
        self.passed < TRIAL
    }

    /// The chance that this computer's next answer is checked again. A failure costs half
    /// of what is held, so with this share an answer that did not come from the agreed
    /// model loses, on average, one and a half times the pay it was after.
    pub fn share(&self) -> f64 {
        if self.on_trial() {
            return 1.0;
        }
        (3.0 / (1.0 + self.held as f64)).clamp(LEAST_SHARE, 1.0)
    }
}

fn say(what: &str, more: Value) -> Value {
    let mut answer = json!({ "say": what });
    if let (Some(answer), Value::Object(more)) = (answer.as_object_mut(), more) {
        answer.extend(more);
    }
    answer
}

fn refused(why: &str) -> Value {
    say("refused", json!({ "reason": why }))
}

/// Who signed a message for this network, if the signature is good.
fn signer(message: &Value) -> Option<String> {
    let mut rest = message.as_object()?.clone();
    let signature = rest.remove("signature")?;
    let computer = rest.get("computer")?.as_str()?.to_string();
    let key = public_key_of(&computer).ok()?;
    verify_canonical(&key, &rest, signature.as_str()?).ok()?;
    (rest.get("network")? == NETWORK_ID).then_some(computer)
}

/// Whether a message has nothing in it but these. The whole message is stored and shown.
fn only(message: &Value, fields: &[&str]) -> bool {
    let always = ["what", "network", "computer", "signature"];
    message.as_object().is_some_and(|all| {
        all.keys()
            .all(|field| always.contains(&field.as_str()) || fields.contains(&field.as_str()))
    })
}

/// An answer is its text, the length in bytes of every piece the model wrote, and
/// whether the model ended by itself or reached the limit.
fn usable(answer: &Value) -> bool {
    let words = answer["text"].as_str().unwrap_or("");
    let pieces: Vec<usize> = serde_json::from_value(answer["pieces"].clone()).unwrap_or_default();
    let limit = ANSWER_TOKENS as usize;
    let (mut at, mut most) = (0, 0);
    for piece in &pieces {
        if !(1..=LONGEST_PIECE).contains(piece) {
            return false;
        }
        // Whole letters only: Ollama joins the pieces of a letter that took several.
        let Some(part) = words.get(at..at + piece) else {
            return false;
        };
        at += piece;
        most += if part.is_ascii() { 1 } else { *piece };
    }
    at == words.len()
        && !words.trim().is_empty()
        && words.len() <= MAX_ANSWER_BYTES
        && pieces.len() <= limit
        && match answer["ended"].as_str() {
            Some("stop") => true,
            // A letter that the limit cut in two is left out; it takes four pieces at most.
            Some("length") => most + 3 >= limit,
            _ => false,
        }
}

/// Answer one message sent to the desk.
pub fn answer(book: &mut Book, message: &Value, now_ms: i64) -> Result<Value, String> {
    let Some(from_ms) = book.desk.as_ref().map(|desk| desk.from_ms) else {
        return Ok(say("closed", json!({})));
    };
    if now_ms < from_ms {
        return Ok(say("closed", json!({ "opens": rfc3339(from_ms) })));
    }
    let Some(computer) = signer(message) else {
        return Ok(refused("the signature does not fit"));
    };
    let reference = book
        .desk
        .as_ref()
        .is_some_and(|desk| desk.references.contains(&computer));
    match (message["what"].as_str().unwrap_or(""), reference) {
        // Only for computers that have the agreed model, so that no job waits for nothing.
        ("next", _) if message["model"] != MODEL_DIGEST => {
            Ok(say("model", json!({ "model": model() })))
        }
        ("next", false) => book.next_job(&computer, now_ms),
        ("next", true) => book.next_recheck(&computer, now_ms),
        ("answer", false) => book.take_answer(&computer, message, now_ms),
        ("recheck", true) => book.take_recheck(&computer, message, now_ms),
        _ => Ok(refused("not for this computer")),
    }
}

/// One number for the code in a job, and one for each of its longer lines. Spaces do not count.
fn fingerprints(job: &str) -> (i64, BTreeSet<i64>) {
    let code = job.split("```").nth(1).unwrap_or(job);
    let number = |line: &String| {
        let hash = Sha256::digest(line.as_bytes());
        i64::from_be_bytes(hash[..8].try_into().expect("32 bytes"))
    };
    let lines: Vec<String> = code
        .lines()
        .map(|line| line.split_whitespace().collect())
        .filter(|line: &String| !line.is_empty())
        .collect();
    let long: BTreeSet<i64> = lines.iter().filter(|l| l.len() >= 20).map(number).collect();
    let all = || lines.iter().map(number).collect();
    (
        number(&lines.concat()),
        if long.is_empty() { all() } else { long },
    )
}

impl Book {
    /// Add jobs, one JSON object per line with `source` and `text`. Code that was in a job
    /// before is not asked about again, see `seen_before`.
    pub fn add_jobs<'a>(&mut self, lines: impl Iterator<Item = &'a str>) -> Result<usize, String> {
        let mut added = 0;
        for line in lines.filter(|line| !line.trim().is_empty()) {
            let job: Value = serde_json::from_str(line).map_err(text)?;
            let words = job["text"].as_str().ok_or("a job has no text")?;
            if words.is_empty() || words.len() > MAX_JOB_BYTES || !job["source"].is_object() {
                return Err("a job is empty, too long or without its source".to_string());
            }
            let (code, lines) = fingerprints(words);
            if self.seen_before(code, &lines)? {
                continue;
            }
            added += self
                .db
                .prepare_cached(
                    "INSERT OR IGNORE INTO jobs (id, code, question, source, text) VALUES (?1, ?2, ?3, ?4, ?5)",
                )
                .map_err(text)?
                .execute(params![
                    sha256_ref(words.as_bytes()),
                    code,
                    job["source"]["question"].as_i64().unwrap_or(0),
                    job["source"].to_string(),
                    words
                ])
                .map_err(text)?;
        }
        Ok(added)
    }

    /// Finished answers are public. When code changes only a little, in a newer version or in
    /// a copy in another project, an old answer would still be found genuine, and somebody
    /// could hand it in. So code is refused when half of its lines were in other jobs before.
    fn seen_before(&self, code: i64, lines: &BTreeSet<i64>) -> Result<bool, String> {
        let mut seen = 0;
        for line in lines {
            seen += self.number(
                "SELECT count(*) FROM code_lines WHERE line = ?1 AND code != ?2",
                &[line, &code],
            )? as usize;
        }
        if 2 * seen >= lines.len() {
            return Ok(true);
        }
        for line in lines {
            self.db
                .prepare_cached("INSERT OR IGNORE INTO code_lines VALUES (?1, ?2)")
                .map_err(text)?
                .execute(params![line, code])
                .map_err(text)?;
        }
        Ok(false)
    }

    fn number(&self, sql: &str, of: &[&dyn rusqlite::ToSql]) -> Result<i64, String> {
        self.db
            .prepare_cached(sql)
            .map_err(text)?
            .query_row(of, |row| row.get(0))
            .map_err(text)
    }

    pub fn standing(&self, computer: &str) -> Result<Standing, String> {
        Ok(Standing {
            held: self.number(
                "SELECT count(*) FROM answers WHERE computer = ?1 AND state = 'held'",
                &[&computer],
            )?,
            passed: self.number(
                "SELECT count(*) FROM (SELECT 1 FROM answers WHERE computer = ?1 AND recheck = 'passed'
                     AND decided > (SELECT coalesce(max(decided), 0) FROM losses WHERE computer = ?1)
                     LIMIT ?2)",
                &[&computer, &TRIAL],
            )?,
        })
    }

    /// Jobs out with computers on trial, and their answers that wait for a check.
    fn on_trial(&self, now_ms: i64) -> Result<i64, String> {
        self.number(
            "WITH busy AS (
                 SELECT holder AS computer FROM jobs WHERE answered = 0 AND until_ms > ?1
                 UNION ALL SELECT computer FROM answers WHERE recheck = 'waiting')
             SELECT count(*) FROM busy
             WHERE (SELECT count(*) FROM (SELECT 1 FROM answers a WHERE a.computer = busy.computer
                      AND a.recheck = 'passed'
                      AND a.decided > (SELECT coalesce(max(decided), 0) FROM losses WHERE computer = busy.computer)
                      LIMIT ?2)) < ?2",
            &[&now_ms, &TRIAL],
        )
    }

    /// The job this computer already has, or the next one nobody has.
    fn next_job(&mut self, computer: &str, now_ms: i64) -> Result<Value, String> {
        let find = |sql: &str, of: &[&dyn rusqlite::ToSql]| {
            self.db
                .prepare_cached(sql)
                .map_err(text)?
                .query_row(of, |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .optional()
                .map_err(text)
        };
        let mut job = find(
            "SELECT id, text FROM jobs WHERE holder = ?1 AND answered = 0 AND until_ms > ?2",
            &[&computer, &now_ms],
        )?;
        if job.is_none() {
            let ahead = self.number(
                "SELECT count(*) FROM answers WHERE computer = ?1 AND state = 'held'
                     AND seq >= (SELECT min(seq) FROM answers WHERE computer = ?1 AND recheck = 'waiting')",
                &[&computer],
            )?;
            let standing = self.standing(computer)?;
            if ahead > MAX_AHEAD.max(standing.held / 2) {
                return Ok(say(
                    "wait",
                    json!({ "reason": "some of your answers are being checked" }),
                ));
            }
            if standing.on_trial() && self.on_trial(now_ms)? >= MAX_ON_TRIAL {
                return Ok(say(
                    "wait",
                    json!({ "reason": "many new computers are being checked" }),
                ));
            }
            job = find(
                // A job nobody can answer goes to the back of the line, not to everybody in turn.
                // Nor does it go back to a computer whose answer to it failed.
                "SELECT id, text FROM jobs WHERE answered = 0 AND +until_ms <= ?1
                     AND NOT EXISTS (SELECT 1 FROM answers a WHERE a.job = jobs.id AND a.computer = ?2
                                     AND a.state = 'failed')
                 ORDER BY handed, seq LIMIT 1",
                &[&now_ms, &computer],
            )?;
            let Some((id, _)) = &job else {
                return Ok(say("wait", json!({ "reason": "no jobs right now" })));
            };
            self.db
                .execute(
                    "UPDATE jobs SET holder = ?2, until_ms = ?3, handed = handed + 1 WHERE id = ?1",
                    params![id, computer, now_ms + JOB_MS],
                )
                .map_err(text)?;
        }
        let (id, words) = job.expect("found above");
        Ok(say(
            "job",
            json!({ "job": { "id": id, "text": words }, "model": model() }),
        ))
    }

    fn take_answer(
        &mut self,
        computer: &str,
        message: &Value,
        now_ms: i64,
    ) -> Result<Value, String> {
        if !only(message, &["job", "text", "pieces", "ended"]) || !usable(message) {
            return Ok(refused("not a usable answer"));
        }
        let original = message.to_string();
        let id = sha256_ref(original.as_bytes());
        if self.number("SELECT count(*) FROM answers WHERE id = ?1", &[&id])? > 0 {
            // It arrived before, and only the thanks got lost.
            return Ok(say("thanks", json!({})));
        }
        let job = message["job"].as_str().unwrap_or("");
        let theirs = self.number(
            "SELECT count(*) FROM jobs WHERE id = ?1 AND holder = ?2 AND answered = 0",
            &[&job, &computer],
        )?;
        if theirs == 0 {
            return Ok(refused("this job is not open for this computer"));
        }
        let standing = self.standing(computer)?;
        let share = standing.share();
        let drawn = share >= 1.0 || self.desk.as_mut().is_some_and(|desk| (desk.draw)() < share);
        self.db
            .execute(
                "INSERT INTO answers (id, job, computer, received_ms, state, recheck, trial, json)
                 VALUES (?1, ?2, ?3, ?4, 'held', ?5, ?6, ?7)",
                params![
                    id,
                    job,
                    computer,
                    now_ms,
                    if drawn { "waiting" } else { "none" },
                    standing.on_trial(),
                    original
                ],
            )
            .map_err(text)?;
        self.db
            .execute("UPDATE jobs SET answered = 1 WHERE id = ?1", params![job])
            .map_err(text)?;
        Ok(say("thanks", json!({})))
    }

    /// The oldest answer this reference computer has not looked at yet. New names cost
    /// nothing, so theirs come last. So does one that was handed out before and came to
    /// nothing: it never blocks the others.
    fn next_recheck(&mut self, reference: &str, now_ms: i64) -> Result<Value, String> {
        self.leases.retain(|_, (_, until)| *until > now_ms);
        let waiting = self
            .db
            .prepare_cached(
                "SELECT a.id, a.json, j.text FROM answers a JOIN jobs j ON j.id = a.job
                 WHERE a.recheck = 'waiting'
                   AND NOT EXISTS (SELECT 1 FROM rechecks r WHERE r.answer = a.id AND r.reference = ?1)
                 ORDER BY a.trial, a.handed, a.seq LIMIT ?2",
            )
            .map_err(text)?
            .query_map(params![reference, 1 + self.leases.len() as i64], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                ))
            })
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        let free = waiting
            .into_iter()
            .find(|(id, ..)| self.leases.get(id).is_none_or(|(by, _)| by == reference));
        let Some((id, original, words)) = free else {
            return Ok(say("wait", json!({ "reason": "nothing to check" })));
        };
        let original: Value = serde_json::from_str(&original).map_err(text)?;
        self.db
            .execute(
                "UPDATE answers SET handed = handed + 1 WHERE id = ?1",
                params![id],
            )
            .map_err(text)?;
        self.leases
            .insert(id.clone(), (reference.to_string(), now_ms + LEASE_MS));
        Ok(say(
            "recheck",
            json!({
                "answer": {
                    "id": id, "text": original["text"], "pieces": original["pieces"], "ended": original["ended"],
                },
                "job": { "id": original["job"], "text": words },
                "model": model(),
            }),
        ))
    }

    fn take_recheck(
        &mut self,
        reference: &str,
        message: &Value,
        now_ms: i64,
    ) -> Result<Value, String> {
        let id = message["answer"].as_str().unwrap_or("");
        let found = serde_json::from_value::<Recheck>(message["found"].clone())
            .ok()
            .filter(|found| {
                only(message, &["answer", "found"]) && found.misses.len() <= ANSWER_TOKENS as usize
            });
        let Some(found) = found else {
            return Ok(refused("not a usable re-check"));
        };
        let answer = self
            .db
            .query_row(
                "SELECT computer, recheck = 'waiting'
                     AND NOT EXISTS (SELECT 1 FROM rechecks WHERE answer = ?1 AND reference = ?2)
                 FROM answers WHERE id = ?1",
                params![id, reference],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, bool>(1)?)),
            )
            .optional()
            .map_err(text)?;
        self.leases.remove(id);
        let computer = match answer {
            None => return Ok(refused("no such answer")),
            // It arrived before, or the matter was decided meanwhile.
            Some((_, false)) => return Ok(say("thanks", json!({}))),
            Some((computer, true)) => computer,
        };
        let passed = rules::genuine(&found);
        self.db
            .execute(
                "INSERT INTO rechecks (answer, reference, passed, received_ms, json) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![id, reference, passed, now_ms, message.to_string()],
            )
            .map_err(text)?;
        let decided = self.db.last_insert_rowid();
        let failures = self.number(
            "SELECT count(*) FROM rechecks WHERE answer = ?1 AND passed = 0",
            &[&id],
        )?;
        // One computer may be mistaken. Only two that agree take pay away.
        if passed || failures >= 2 {
            self.db
                .execute(
                    "UPDATE answers SET recheck = ?2, state = ?3, decided = ?4 WHERE id = ?1",
                    params![
                        id,
                        if passed { "passed" } else { "failed" },
                        if passed { "held" } else { "failed" },
                        decided
                    ],
                )
                .map_err(text)?;
        }
        if !passed && failures >= 2 {
            self.take_half(&computer, id, decided, now_ms)?;
            // The job was not done, so somebody else gets it.
            self.db
                .execute(
                    "UPDATE jobs SET answered = 0, holder = NULL, until_ms = 0
                     WHERE id = (SELECT job FROM answers WHERE id = ?1)",
                    params![id],
                )
                .map_err(text)?;
            self.forget_old_failures()?;
        }
        Ok(say("thanks", json!({})))
    }

    /// What a failure costs: half of what the computer has on hold. Which half is drawn by
    /// the database, whose `random()` cannot be guessed from outside.
    fn take_half(
        &mut self,
        computer: &str,
        answer: &str,
        decided: i64,
        now_ms: i64,
    ) -> Result<(), String> {
        let half = (self.standing(computer)?.held + 1) / 2;
        self.db
            .execute(
                "INSERT INTO losses (computer, answer, decided, answers, at_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![computer, answer, decided, half, now_ms],
            )
            .map_err(text)?;
        let lost = self
            .db
            .prepare_cached(
                "UPDATE answers SET state = 'lost', recheck = iif(recheck = 'waiting', 'none', recheck)
                 WHERE id IN (SELECT id FROM answers WHERE computer = ?1 AND state = 'held' ORDER BY random() LIMIT ?2)
                 RETURNING job",
            )
            .map_err(text)?
            .query_map(params![computer, half], |row| row.get::<_, String>(0))
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        for job in lost {
            self.forget_text(&job)?;
        }
        Ok(())
    }

    /// The text of a finished job can be made again from its source.
    fn forget_text(&self, job: &str) -> Result<(), String> {
        self.db
            .execute("UPDATE jobs SET text = NULL WHERE id = ?1", params![job])
            .map(|_| ())
            .map_err(text)
    }

    fn forget_old_failures(&self) -> Result<(), String> {
        let kept = self
            .desk
            .as_ref()
            .map_or(FAILED_KEPT, |desk| desk.failed_kept);
        let old =
            "SELECT seq FROM answers WHERE state = 'failed' ORDER BY seq DESC LIMIT -1 OFFSET ?1";
        for table in [
            format!("DELETE FROM rechecks WHERE answer IN (SELECT id FROM answers WHERE seq IN ({old}))"),
            format!("DELETE FROM answers WHERE seq IN ({old})"),
        ] {
            self.db.execute(&table, params![kept]).map_err(text)?;
        }
        Ok(())
    }

    /// Pay what has been held for a week, for computers past their trial. An answer is paid
    /// only when everything the computer sent during that week, and that was drawn, has been
    /// checked. So a fake never gets away because the reference computers are slow or off.
    pub fn settle(&mut self, now_ms: i64) -> Result<usize, String> {
        let Some(from_ms) = self.desk.as_ref().map(|desk| desk.from_ms) else {
            return Ok(0);
        };
        if now_ms >= from_ms {
            self.remember_opening(from_ms)?;
        }
        let computers = self
            .db
            .prepare_cached(
                "SELECT DISTINCT +computer FROM answers WHERE state = 'held' AND received_ms <= ?1",
            )
            .map_err(text)?
            .query_map(params![now_ms - HOLD_MS], |row| row.get::<_, String>(0))
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        let mut paid = 0;
        for computer in computers {
            if self.standing(&computer)?.on_trial() {
                continue;
            }
            let checked_until = self.number(
                "SELECT min(?2, coalesce((SELECT min(received_ms) FROM answers
                     WHERE computer = ?1 AND recheck = 'waiting'), ?2))",
                &[&computer, &now_ms],
            )?;
            let due = self
                .db
                .prepare_cached(
                    "SELECT id, job FROM answers WHERE computer = ?1 AND state = 'held'
                       AND received_ms <= ?2 ORDER BY seq LIMIT 500",
                )
                .map_err(text)?
                .query_map(params![computer, checked_until - HOLD_MS], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })
                .map_err(text)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(text)?;
            for (id, job) in due {
                match self.pay_held(&computer, &id, &job, now_ms) {
                    Ok(()) => paid += 1,
                    // Whatever is wrong with one answer, the others are paid.
                    Err(error) => eprintln!("desk: {id} was not paid: {error}"),
                }
            }
        }
        Ok(paid)
    }

    fn pay_held(&mut self, computer: &str, id: &str, job: &str, now_ms: i64) -> Result<(), String> {
        self.db
            .execute_batch("SAVEPOINT one_payment")
            .map_err(text)?;
        // Nobody is paid for checking, so there is no checker to name.
        let done = self
            .pay(
                job,
                id,
                &format!("{HELD}{id}"),
                (computer, JOB_CREDITS),
                ("", 0),
                now_ms,
            )
            .and_then(|()| {
                self.db
                    .execute(
                        "UPDATE answers SET state = 'paid' WHERE id = ?1",
                        params![id],
                    )
                    .map_err(text)
            })
            .and_then(|_| self.forget_text(job));
        let end = if done.is_ok() {
            "RELEASE one_payment"
        } else {
            "ROLLBACK TO one_payment; RELEASE one_payment"
        };
        self.db.execute_batch(end).map_err(text)?;
        done
    }

    /// The signed originals behind an answer. Nothing is shown before it is settled.
    pub(crate) fn answer_evidence(&self, id: &str) -> Result<Option<Value>, String> {
        let read = |json: String| serde_json::from_str::<Value>(&json).map_err(text);
        let found = self
            .db
            .query_row(
                "SELECT a.json, a.state, a.received_ms, j.source FROM answers a JOIN jobs j ON j.id = a.job
                 WHERE a.id = ?1 AND a.state != 'held'",
                params![id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, String>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(text)?;
        let Some((original, state, received_ms, source)) = found else {
            return Ok(None);
        };
        let rechecks = self
            .db
            .prepare("SELECT json FROM rechecks WHERE answer = ?1 ORDER BY seq")
            .map_err(text)?
            .query_map(params![id], |row| row.get::<_, String>(0))
            .map_err(text)?
            .map(|json| json.map_err(text).and_then(read))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(json!({
            "answer": read(original)?, "state": state, "received": rfc3339(received_ms),
            "source": read(source)?, "model": model(), "rechecks": rechecks,
        })))
    }

    /// The desk's part of the published count.
    pub(crate) fn desk_count(&self) -> Result<Value, String> {
        let list = |sql: &str, one: fn(&rusqlite::Row) -> rusqlite::Result<Value>| {
            self.db
                .prepare(sql)
                .map_err(text)?
                .query_map([], one)
                .map_err(text)?
                .collect::<Result<Vec<_>, _>>()
                .map_err(text)
        };
        Ok(json!({
            "onHold": list(
                "SELECT computer, count(*) FROM answers WHERE state = 'held' GROUP BY computer ORDER BY 2 DESC, 1",
                |row| Ok(json!({
                    "computer": row.get::<_, String>(0)?,
                    "credits": row.get::<_, i64>(1)? * i64::from(JOB_CREDITS),
                })),
            )?,
            // The newest only: names cost nothing, so the list could be made endless.
            "failed": list(
                "SELECT computer, answers, at_ms, answer FROM losses ORDER BY seq DESC LIMIT 200",
                |row| Ok(json!({
                    "computer": row.get::<_, String>(0)?,
                    "creditsLost": row.get::<_, i64>(1)? * i64::from(JOB_CREDITS),
                    "at": rfc3339(row.get(2)?),
                    "answer": row.get::<_, String>(3)?,
                })),
            )?,
            "jobsLeft": self.number("SELECT count(*) FROM jobs WHERE answered = 0", &[])?,
            "references": self.desk.as_ref().map(|desk| desk.references.clone()),
        }))
    }
}

fn model() -> Value {
    json!({ "name": MODEL, "digest": MODEL_DIGEST, "window": WINDOW, "answerTokens": ANSWER_TOKENS })
}
