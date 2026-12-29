//! The book: what the keeper received, in the order it arrived, and the
//! official payments. Rules 2 and 3 are enforced by the database itself:
//! payments are unique per job, per result and per check, and can never be
//! changed or removed.

use std::{collections::HashMap, ffi::OsStr, path::Path};

use rusqlite::{params, Connection, OptionalExtension};
use serde_json::{json, Value};

use crate::{
    audit_labor::{
        allocate_credits, sha256_ref, verify_signed_contribution, verify_signed_verification,
        verify_signed_work_unit_claim, AuditWorkUnitClaim, NodeContribution, VerificationResult,
        WORK_UNIT_CLAIM_TTL_MS,
    },
    desk::{self, Desk},
    rules,
    wallet_link::WalletLink,
};

/// How far another computer's clock may run ahead of ours.
const CLOCK_AHEAD_MS: i64 = 5 * 60 * 1000;
/// The app's own allowance between taking a job and signing its result.
const CLAIM_SKEW_MS: i64 = 60 * 1000;
/// Checks kept while their result has not arrived, so nobody can fill the disk
/// with checks of results that do not exist.
const MAX_LONE_CHECKS: i64 = 20_000;
const MAX_TRIED: usize = 100_000;
/// The app's own are 83 letters at most.
const MAX_ID_LETTERS: usize = 200;

#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    Stored,
    Skipped(&'static str),
}
use Taken::{Skipped, Stored};

pub struct Book {
    pub(crate) db: Connection,
    /// The job desk, once it has a date and reference computers.
    pub desk: Option<Desk>,
    /// When it first opened, as written in the book.
    opened_ms: Option<i64>,
    /// Answers a reference computer is checking: by whom, and until when.
    pub(crate) leases: HashMap<String, (String, i64)>,
    start_ms: i64,
    /// How often an id was asked for, so one that never arrives moves to the
    /// back of the line. In memory only.
    tried: HashMap<String, u32>,
    /// Wallet addresses are taken while this is set, with `KEEPER_WALLETS`.
    takes_wallets: bool,
    /// Set from the first time they were taken, for good. Until then nothing in the
    /// book is about them, and the keeper answers exactly as it did before it knew
    /// of them. From then on they are part of the record: shown and checked,
    /// whatever the setting says later.
    knows_wallets: bool,
}

/// Made the first time wallet addresses are taken, and not before. From then on they
/// are made again at every start, in case a guard or the index went missing.
const WALLET_TABLES: &str = "
    CREATE TABLE IF NOT EXISTS wallets (
        seq INTEGER PRIMARY KEY AUTOINCREMENT,
        computer TEXT NOT NULL UNIQUE,
        address TEXT NOT NULL,
        received_ms INTEGER NOT NULL,
        json TEXT NOT NULL,
        previous TEXT NOT NULL,
        seal TEXT NOT NULL);
    CREATE TRIGGER IF NOT EXISTS wallets_fixed BEFORE UPDATE ON wallets
        BEGIN SELECT RAISE(ABORT, 'a wallet address cannot be changed'); END;
    CREATE TRIGGER IF NOT EXISTS wallets_kept BEFORE DELETE ON wallets
        BEGIN SELECT RAISE(ABORT, 'a wallet address cannot be removed'); END;
    CREATE INDEX IF NOT EXISTS payments_worker ON payments(worker);";

/// What `KEEPER_WALLETS` says: `on`, `off`, or nothing when it is left out or empty.
/// Anything else is a mistake, and the keeper does not start with one: a keeper that
/// looks switched on and is not would cost people the weeks in which no address of
/// theirs was on record.
pub fn wallets_setting(setting: Option<&OsStr>) -> Result<Option<bool>, String> {
    let Some(setting) = setting else {
        return Ok(None);
    };
    // Only plain spaces and line ends are forgiven, as a settings file leaves them.
    match setting
        .to_str()
        .map(|text| text.trim_matches(|c: char| c.is_ascii_whitespace()))
    {
        Some("") => Ok(None),
        Some("off") => Ok(Some(false)),
        Some("on") => Ok(Some(true)),
        _ => Err("KEEPER_WALLETS can be on or off".to_string()),
    }
}

pub fn millis(time: &str) -> Option<i64> {
    chrono::DateTime::parse_from_rfc3339(time)
        .ok()
        .map(|time| time.timestamp_millis())
}

pub(crate) fn rfc3339(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|time| time.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}

pub(crate) fn text<E: std::fmt::Display>(error: E) -> String {
    error.to_string()
}

impl Book {
    /// Open the book. `start_ms` counts only the very first time: the start of
    /// the official count is written once and never moves.
    pub fn open(path: &Path, start_ms: i64) -> Result<Self, String> {
        Self::prepare(Connection::open(path).map_err(text)?, start_ms)
    }

    pub fn in_memory(start_ms: i64) -> Result<Self, String> {
        Self::prepare(Connection::open_in_memory().map_err(text)?, start_ms)
    }

    fn prepare(db: Connection, start_ms: i64) -> Result<Self, String> {
        db.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
             CREATE TABLE IF NOT EXISTS results (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT,
                 id TEXT NOT NULL UNIQUE,
                 job TEXT NOT NULL,
                 worker TEXT NOT NULL,
                 unpaid_reason TEXT,
                 created_ms INTEGER NOT NULL,
                 received_ms INTEGER NOT NULL,
                 json TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS results_job ON results(job);
             CREATE TABLE IF NOT EXISTS checks (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT,
                 id TEXT NOT NULL UNIQUE,
                 result TEXT NOT NULL,
                 checker TEXT NOT NULL,
                 created_ms INTEGER NOT NULL,
                 received_ms INTEGER NOT NULL,
                 json TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS checks_result ON checks(result);
             CREATE TABLE IF NOT EXISTS set_aside (
                 id TEXT PRIMARY KEY, reason TEXT NOT NULL) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS payments (
                 seq INTEGER PRIMARY KEY AUTOINCREMENT,
                 job TEXT NOT NULL UNIQUE,
                 result TEXT NOT NULL UNIQUE,
                 \"check\" TEXT NOT NULL UNIQUE,
                 worker TEXT NOT NULL,
                 worker_credits INTEGER NOT NULL,
                 checker TEXT NOT NULL,
                 checker_credits INTEGER NOT NULL,
                 paid_ms INTEGER NOT NULL,
                 previous TEXT NOT NULL,
                 seal TEXT NOT NULL);
             CREATE TRIGGER IF NOT EXISTS payments_fixed BEFORE UPDATE ON payments
                 BEGIN SELECT RAISE(ABORT, 'official payments cannot be changed'); END;
             CREATE TRIGGER IF NOT EXISTS payments_kept BEFORE DELETE ON payments
                 BEGIN SELECT RAISE(ABORT, 'official payments cannot be removed'); END;",
        )
        .map_err(text)?;
        db.execute_batch(desk::TABLES).map_err(text)?;
        db.execute(
            "INSERT OR IGNORE INTO meta VALUES ('start_ms', ?1)",
            params![start_ms.to_string()],
        )
        .map_err(text)?;
        let start_ms = db
            .query_row("SELECT value FROM meta WHERE key = 'start_ms'", [], |row| {
                row.get::<_, String>(0)
            })
            .map_err(text)?
            .parse()
            .map_err(text)?;
        let opened_ms = db
            .query_row(
                "SELECT value FROM meta WHERE key = 'opened_ms'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(text)?
            .map(|value| value.parse().map_err(text))
            .transpose()?;
        let knows_wallets = db
            .prepare("SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'wallets'")
            .map_err(text)?
            .exists([])
            .map_err(text)?;
        if knows_wallets {
            db.execute_batch(WALLET_TABLES).map_err(text)?;
        }
        Ok(Self {
            db,
            desk: None,
            opened_ms,
            leases: HashMap::new(),
            start_ms,
            tried: HashMap::new(),
            takes_wallets: false,
            knows_wallets,
        })
    }

    pub fn start_ms(&self) -> i64 {
        self.start_ms
    }

    /// The book as the keeper itself opens it, whatever it goes on to do. The setting
    /// is read before anything is touched, so that a mistake in it leaves no trace.
    /// The seals are checked whatever it says. And a book that has once taken
    /// addresses does not open without a word about them: a start that forgot the
    /// setting would otherwise stop the taking in silence.
    pub fn for_keeper(path: &Path, start_ms: i64, wallets: Option<&OsStr>) -> Result<Self, String> {
        let wallets = wallets_setting(wallets)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(text)?;
        }
        let mut book = Self::open(path, start_ms)?;
        if !book.seals_hold()? {
            return Err(
                "a payment or an address in the book was altered; not starting".to_string(),
            );
        }
        if wallets.is_none() && book.knows_wallets {
            return Err(
                "this book has taken wallet addresses: set KEEPER_WALLETS to on, or to off to take no new ones"
                    .to_string(),
            );
        }
        book.take_wallets(wallets == Some(true))?;
        Ok(book)
    }

    /// Whether a new address is taken now.
    pub fn takes_wallets(&self) -> bool {
        self.takes_wallets
    }

    /// Whether addresses are part of what this book shows: from the first time they
    /// were taken, for good.
    pub fn shows_wallets(&self) -> bool {
        self.knows_wallets
    }

    /// Take wallet addresses, or stop taking new ones. Their table is made the first
    /// time, and from then on it stays, with all that is on record.
    pub fn take_wallets(&mut self, yes: bool) -> Result<(), String> {
        if yes && !self.knows_wallets {
            self.db.execute_batch(WALLET_TABLES).map_err(text)?;
            self.knows_wallets = true;
        }
        self.takes_wallets = yes;
        Ok(())
    }

    /// Everything done in `work` is kept, or none of it.
    pub fn together<T>(
        &mut self,
        work: impl FnOnce(&mut Self) -> Result<T, String>,
    ) -> Result<T, String> {
        self.db.execute_batch("BEGIN IMMEDIATE").map_err(text)?;
        let done = work(self);
        let end = if done.is_ok() { "COMMIT" } else { "ROLLBACK" };
        self.db.execute_batch(end).map_err(text)?;
        done
    }

    fn has(&self, sql: &str, id: &str) -> Result<bool, String> {
        self.db
            .prepare_cached(sql)
            .map_err(text)?
            .exists(params![id])
            .map_err(text)
    }

    fn is_set_aside(&self, id: &str) -> Result<bool, String> {
        self.has("SELECT 1 FROM set_aside WHERE id = ?1", id)
    }

    fn set_aside(&self, id: &str, reason: &'static str) -> Result<Taken, String> {
        self.db
            .execute(
                "INSERT OR IGNORE INTO set_aside VALUES (?1, ?2)",
                params![id, reason],
            )
            .map_err(text)?;
        Ok(Skipped(reason))
    }

    /// Of the results a computer offers, the ones to ask for.
    pub fn wanted_results(&mut self, ids: &[String], limit: usize) -> Result<Vec<String>, String> {
        self.wanted(ids, limit, "SELECT 1 FROM results WHERE id = ?1")
    }

    /// Of the checks a computer offers, the ones to ask for. A check whose
    /// result is still missing is asked for again: the app sends a result only
    /// together with its check, and stops listing it once it is checked.
    pub fn wanted_checks(&mut self, ids: &[String], limit: usize) -> Result<Vec<String>, String> {
        self.wanted(
            ids,
            limit,
            "SELECT 1 FROM checks c JOIN results r ON r.id = c.result WHERE c.id = ?1",
        )
    }

    fn wanted(&mut self, ids: &[String], limit: usize, have: &str) -> Result<Vec<String>, String> {
        let mut wanted = vec![];
        for id in ids {
            if usable([id])
                && !wanted.contains(id)
                && !self.is_set_aside(id)?
                && !self.has(have, id)?
            {
                wanted.push(id.clone());
            }
        }
        wanted.sort_by_key(|id| self.tried.get(id).copied().unwrap_or(0));
        wanted.truncate(limit);
        if self.tried.len() > MAX_TRIED {
            self.tried.clear();
        }
        for id in &wanted {
            *self.tried.entry(id.clone()).or_default() += 1;
        }
        Ok(wanted)
    }

    /// Store a result, if it is valid and belongs to the official count.
    ///
    /// Only a record with a good signature may leave a mark, so nobody can
    /// block another computer's work by sending rubbish under its id.
    pub fn take_result(
        &mut self,
        result: &NodeContribution,
        claims: &[AuditWorkUnitClaim],
        now_ms: i64,
    ) -> Result<Taken, String> {
        let id = &result.contribution_id;
        if !usable([id, &result.campaign_id, &result.work_unit_id]) {
            return Ok(Skipped("not a usable id"));
        }
        if self.has("SELECT 1 FROM results WHERE id = ?1", id)? || self.is_set_aside(id)? {
            return Ok(Skipped("already known"));
        }
        if verify_signed_contribution(result).is_err() {
            return Ok(Skipped("bad signature or damaged"));
        }
        let Some(created_ms) = millis(&result.created_at) else {
            return Ok(Skipped("unreadable date"));
        };
        if created_ms < self.start_ms {
            return self.set_aside(id, "made before the official count began");
        }
        if created_ms > now_ms + CLOCK_AHEAD_MS {
            return Ok(Skipped("dated in the future"));
        }
        if rules::job_credits(&result.campaign_id, &result.work_unit_id).is_none() {
            return self.set_aside(id, "no such job");
        }
        if !claims
            .iter()
            .any(|claim| claim_covers(claim, result, created_ms))
        {
            return Ok(Skipped("no valid claim for this job came with it"));
        }
        self.db
            .execute(
                "INSERT INTO results (id, job, worker, unpaid_reason, created_ms, received_ms, json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    id,
                    result.work_unit_id,
                    result.worker_agent_id,
                    rules::unreadable(result),
                    created_ms,
                    now_ms,
                    serde_json::to_string(result).map_err(text)?
                ],
            )
            .map_err(text)?;
        self.pay_if_due(id, now_ms)?;
        Ok(Stored)
    }

    pub fn take_check(&mut self, check: &VerificationResult, now_ms: i64) -> Result<Taken, String> {
        let id = &check.verification_id;
        if !usable([id, &check.target_contribution_id]) || id.starts_with(desk::HELD) {
            return Ok(Skipped("not a usable id"));
        }
        if self.has("SELECT 1 FROM checks WHERE id = ?1", id)? || self.is_set_aside(id)? {
            return Ok(Skipped("already known"));
        }
        if verify_signed_verification(check).is_err() {
            return Ok(Skipped("bad signature or damaged"));
        }
        let Some(created_ms) = millis(&check.created_at) else {
            return Ok(Skipped("unreadable date"));
        };
        if created_ms < self.start_ms || self.is_set_aside(&check.target_contribution_id)? {
            return self.set_aside(id, "check of work outside the official count");
        }
        if created_ms > now_ms + CLOCK_AHEAD_MS {
            return Ok(Skipped("dated in the future"));
        }
        let known = self.has(
            "SELECT 1 FROM results WHERE id = ?1",
            &check.target_contribution_id,
        )?;
        if !known {
            let lone: i64 = self
                .db
                .query_row(
                    "SELECT count(*) FROM checks c
                     WHERE NOT EXISTS (SELECT 1 FROM results r WHERE r.id = c.result)",
                    [],
                    |row| row.get(0),
                )
                .map_err(text)?;
            if lone >= MAX_LONE_CHECKS {
                return Ok(Skipped("too many checks are waiting for their result"));
            }
        }
        self.db
            .execute(
                "INSERT INTO checks (id, result, checker, created_ms, received_ms, json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    id,
                    check.target_contribution_id,
                    check.verifier_agent_id,
                    created_ms,
                    now_ms,
                    serde_json::to_string(check).map_err(text)?
                ],
            )
            .map_err(text)?;
        self.pay_if_due(&check.target_contribution_id, now_ms)?;
        Ok(Stored)
    }

    /// Rule 3. A job is paid once, to the first result that has a readable
    /// answer and a valid check; of its checks, the first received is paid.
    /// A result nobody checked cannot hold up a job. Once paid, it is final.
    /// Results that arrive after the job desk has opened are not paid.
    fn pay_if_due(&mut self, result_id: &str, now_ms: i64) -> Result<(), String> {
        let row = self
            .db
            .query_row(
                "SELECT job, json FROM results r WHERE id = ?1 AND unpaid_reason IS NULL AND received_ms < ?2
                 AND NOT EXISTS (SELECT 1 FROM payments p WHERE p.job = r.job)",
                params![result_id, self.desk_opens()],
                |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
            )
            .optional()
            .map_err(text)?;
        let Some((job, result)) = row else {
            return Ok(());
        };
        let result: NodeContribution = serde_json::from_str(&result).map_err(text)?;
        let checks = self
            .db
            .prepare("SELECT json FROM checks WHERE result = ?1 ORDER BY seq")
            .map_err(text)?
            .query_map(params![result_id], |row| row.get::<_, String>(0))
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        for check in checks {
            let check: VerificationResult = serde_json::from_str(&check).map_err(text)?;
            // The app's own test that this check really fits this result, says
            // "accepted" and comes from another computer. Its amounts are not used.
            if allocate_credits(&result, &check).is_err() {
                continue;
            }
            let credits = rules::job_credits(&result.campaign_id, &job).unwrap_or(0);
            self.pay(
                &job,
                result_id,
                &check.verification_id,
                (&result.worker_agent_id, credits),
                (&check.verifier_agent_id, rules::CHECK_CREDITS),
                now_ms,
            )?;
            break;
        }
        Ok(())
    }

    /// The day the job desk opened, or will open. Once it has opened there is no way back to
    /// paying by the older rules, whatever the settings say.
    fn desk_opens(&self) -> i64 {
        let set = self.desk.as_ref().map_or(i64::MAX, |desk| desk.from_ms);
        self.opened_ms.map_or(set, |opened| opened.min(set))
    }

    pub(crate) fn remember_opening(&mut self, from_ms: i64) -> Result<(), String> {
        if self.opened_ms.is_none() {
            self.db
                .execute(
                    "INSERT INTO meta VALUES ('opened_ms', ?1)",
                    params![from_ms.to_string()],
                )
                .map_err(text)?;
            self.opened_ms = Some(from_ms);
        }
        Ok(())
    }

    /// Write a payment, sealed to the one before it. The only way to be paid.
    pub(crate) fn pay(
        &mut self,
        job: &str,
        result: &str,
        check: &str,
        worker: (&str, u32),
        checker: (&str, u32),
        now_ms: i64,
    ) -> Result<(), String> {
        let previous = self.last_seal()?;
        let seal = seal(&previous, job, result, check, worker, checker, now_ms);
        self.db
            .execute(
                "INSERT INTO payments (job, result, \"check\", worker, worker_credits,
                     checker, checker_credits, paid_ms, previous, seal)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    job, result, check, worker.0, worker.1, checker.0, checker.1, now_ms, previous,
                    seal
                ],
            )
            .map_err(text)?;
        Ok(())
    }

    fn last_seal(&self) -> Result<String, String> {
        Ok(self
            .db
            .query_row(
                "SELECT seal FROM payments ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(text)?
            .unwrap_or_else(|| "start".to_string()))
    }

    /// Recompute every seal: true when no payment and no address was altered.
    pub fn seals_hold(&self) -> Result<bool, String> {
        let mut rows = self
            .db
            .prepare(
                "SELECT job, result, \"check\", worker, worker_credits, checker, checker_credits,
                        paid_ms, previous, seal FROM payments ORDER BY seq",
            )
            .map_err(text)?;
        let mut rows = rows.query([]).map_err(text)?;
        let mut last = "start".to_string();
        while let Some(row) = rows.next().map_err(text)? {
            let s = |i: usize| row.get::<_, String>(i).map_err(text);
            let n = |i: usize| row.get::<_, u32>(i).map_err(text);
            let expected = seal(
                &last,
                &s(0)?,
                &s(1)?,
                &s(2)?,
                (&s(3)?, n(4)?),
                (&s(5)?, n(6)?),
                row.get(7).map_err(text)?,
            );
            if s(8)? != last || s(9)? != expected {
                return Ok(false);
            }
            last = expected;
        }
        self.wallet_seals_hold()
    }

    fn wallet_seals_hold(&self) -> Result<bool, String> {
        // A book that never took an address has no table of them.
        if !self.knows_wallets {
            return Ok(true);
        }
        let (mut last, mut after) = ("start".to_string(), 0);
        loop {
            // A page at a time: the machine is small.
            let page = self.wallets(after, 1_000)?;
            let rows = page.as_array().map(Vec::as_slice).unwrap_or_default();
            let Some(end) = rows.last() else {
                return Ok(true);
            };
            after = end["seq"].as_i64().unwrap_or(i64::MAX);
            for row in rows {
                let Ok(link) = serde_json::from_value::<WalletLink>(row["record"].clone()) else {
                    return Ok(false);
                };
                let expected = wallet_seal(&last, &link, row["receivedMs"].as_i64().unwrap_or(0));
                if row["computer"] != link.computer.as_str()
                    || row["address"] != link.address.as_str()
                    || row["previous"] != last.as_str()
                    || row["seal"] != expected.as_str()
                {
                    return Ok(false);
                }
                last = expected;
            }
        }
    }

    /// Note the address a computer's earnings go to. The first one stays: whoever
    /// copies a computer's key later cannot turn its earnings away. Only a
    /// computer that was paid for work can have one, so the table cannot be
    /// filled with made-up computers. Returns the address on record, or why not.
    /// Only for a book that takes addresses: any other has no table for them.
    pub fn take_wallet(
        &mut self,
        record: Value,
        now_ms: i64,
    ) -> Result<Result<String, &'static str>, String> {
        let Ok(link) = serde_json::from_value::<WalletLink>(record) else {
            return Ok(Err("not a wallet record"));
        };
        // The app names it with every message, so the usual case comes first.
        let known = self
            .db
            .query_row(
                "SELECT address FROM wallets WHERE computer = ?1",
                params![link.computer],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(text)?;
        if let Some(address) = known {
            return Ok(Ok(address));
        }
        if !self.has(
            "SELECT 1 FROM payments WHERE worker = ?1 LIMIT 1",
            &link.computer,
        )? {
            return Ok(Err("no official payment yet"));
        }
        if link.verify().is_err() {
            return Ok(Err("not a valid wallet record"));
        }
        let previous = self.last_wallet_seal()?;
        self.db
            .execute(
                "INSERT INTO wallets (computer, address, received_ms, json, previous, seal)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    link.computer,
                    link.address,
                    now_ms,
                    serde_json::to_string(&link).map_err(text)?,
                    previous,
                    wallet_seal(&previous, &link, now_ms),
                ],
            )
            .map_err(text)?;
        Ok(Ok(link.address))
    }

    fn last_wallet_seal(&self) -> Result<String, String> {
        Ok(self
            .db
            .query_row(
                "SELECT seal FROM wallets ORDER BY seq DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(text)?
            .unwrap_or_else(|| "start".to_string()))
    }

    /// The addresses in the order they came, each with the record its computer signed.
    pub fn wallets(&self, after: i64, limit: i64) -> Result<Value, String> {
        let rows = self
            .db
            .prepare(
                "SELECT seq, computer, address, received_ms, json, previous, seal
                 FROM wallets WHERE seq > ?1 ORDER BY seq LIMIT ?2",
            )
            .map_err(text)?
            .query_map(params![after, limit], |row| {
                Ok(json!({
                    "seq": row.get::<_, i64>(0)?, "computer": row.get::<_, String>(1)?,
                    "address": row.get::<_, String>(2)?, "receivedMs": row.get::<_, i64>(3)?,
                    "record": serde_json::from_str::<Value>(&row.get::<_, String>(4)?).unwrap_or_default(),
                    "previous": row.get::<_, String>(5)?, "seal": row.get::<_, String>(6)?,
                }))
            })
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        Ok(rows.into())
    }

    /// Payments in the order they were made, so that anyone can recompute the
    /// seals and the totals.
    pub fn payments(&self, after: i64, limit: i64) -> Result<Value, String> {
        let rows = self
            .db
            .prepare(
                "SELECT seq, job, result, \"check\", worker, worker_credits, checker,
                        checker_credits, paid_ms, previous, seal
                 FROM payments WHERE seq > ?1 ORDER BY seq LIMIT ?2",
            )
            .map_err(text)?
            .query_map(params![after, limit], |row| {
                Ok(json!({
                    "seq": row.get::<_, i64>(0)?,
                    "job": row.get::<_, String>(1)?,
                    "result": row.get::<_, String>(2)?,
                    "check": row.get::<_, String>(3)?,
                    "worker": row.get::<_, String>(4)?,
                    "workerCredits": row.get::<_, i64>(5)?,
                    "checker": row.get::<_, String>(6)?,
                    "checkerCredits": row.get::<_, i64>(7)?,
                    "paidMs": row.get::<_, i64>(8)?,
                    "previous": row.get::<_, String>(9)?,
                    "seal": row.get::<_, String>(10)?,
                }))
            })
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        Ok(Value::Array(rows))
    }

    /// The signed originals behind one result: the work and every check of it.
    pub fn evidence(&self, result_id: &str) -> Result<Option<Value>, String> {
        // Answers first. Their ids are fingerprints, while anybody can choose a result's.
        if let Some(answer) = self.answer_evidence(result_id)? {
            return Ok(Some(answer));
        }
        let read = |json: String| serde_json::from_str::<Value>(&json).map_err(text);
        let result = self
            .db
            .query_row(
                "SELECT json FROM results WHERE id = ?1",
                params![result_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(text)?;
        let Some(result) = result else {
            return Ok(None);
        };
        let checks = self
            .db
            .prepare("SELECT json FROM checks WHERE result = ?1 ORDER BY seq LIMIT 50")
            .map_err(text)?
            .query_map(params![result_id], |row| row.get::<_, String>(0))
            .map_err(text)?
            .map(|json| json.map_err(text).and_then(read))
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Some(json!({ "result": read(result)?, "checks": checks })))
    }

    /// The official count, ready to publish.
    pub fn count(&self, now_ms: i64) -> Result<Value, String> {
        let number = |sql: &str| {
            self.db
                .query_row(sql, [], |row| row.get::<_, i64>(0))
                .map_err(text)
        };
        let computers = self
            .db
            .prepare(
                "SELECT who, sum(work), sum(jobs), sum(checking), sum(checks) FROM (
                     SELECT worker who, worker_credits work, 1 jobs, 0 checking, 0 checks FROM payments
                     UNION ALL
                     SELECT checker, 0, 0, checker_credits, 1 FROM payments WHERE checker_credits > 0)
                 GROUP BY who ORDER BY sum(work) + sum(checking) DESC, who",
            )
            .map_err(text)?
            .query_map([], |row| {
                let (work, checking): (i64, i64) = (row.get(1)?, row.get(3)?);
                Ok(json!({
                    "computer": row.get::<_, String>(0)?,
                    "credits": work + checking,
                    "creditsForWork": work, "jobsPaid": row.get::<_, i64>(2)?,
                    "creditsForChecks": checking, "checksPaid": row.get::<_, i64>(4)?,
                }))
            })
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?;
        let unpaid = self
            .db
            .prepare(
                "SELECT coalesce(unpaid_reason,
                     CASE WHEN EXISTS (SELECT 1 FROM payments p WHERE p.job = r.job)
                          THEN 'the job was already paid'
                          WHEN r.received_ms >= ?1 THEN 'not a job the keeper handed out'
                          ELSE 'waiting for a valid check' END) why,
                     count(*)
                 FROM results r
                 WHERE NOT EXISTS (SELECT 1 FROM payments p WHERE p.result = r.id)
                 GROUP BY why ORDER BY 2 DESC, 1",
            )
            .map_err(text)?
            .query_map([self.desk_opens()], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
            })
            .map_err(text)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(text)?
            .into_iter()
            .map(|(why, count)| json!({ "reason": why, "results": count }))
            .collect::<Vec<_>>();
        let mut count = json!({
            "what": "The official WHY count. A computer's own screen shows that computer's estimate.",
            "network": crate::wire::NETWORK_ID,
            "countBegan": rfc3339(self.start_ms),
            "asOf": rfc3339(now_ms),
            "totalCredits": number("SELECT coalesce(sum(worker_credits + checker_credits), 0) FROM payments")?,
            "jobsPaid": number("SELECT count(*) FROM payments")?,
            "resultsReceived": number("SELECT count(*) FROM results")?,
            "unpaid": unpaid,
            "computers": computers,
            "lastSeal": self.last_seal()?,
        });
        if self.desk.is_some() {
            count["desk"] = self.desk_count()?;
        }
        if self.knows_wallets {
            count["walletsNamed"] = number("SELECT count(*) FROM wallets")?.into();
            count["lastWalletSeal"] = self.last_wallet_seal()?.into();
        }
        Ok(count)
    }
}

/// Ids are chosen by the sender, and a paid one stays in the count for ever.
fn usable<const N: usize>(ids: [&String; N]) -> bool {
    ids.iter()
        .all(|id| id.len() <= MAX_ID_LETTERS && id.bytes().all(|b| b.is_ascii_graphic()))
}

fn claim_covers(claim: &AuditWorkUnitClaim, result: &NodeContribution, created_ms: i64) -> bool {
    if claim.campaign_id != result.campaign_id
        || claim.work_unit_id != result.work_unit_id
        || claim.worker_agent_id != result.worker_agent_id
        || verify_signed_work_unit_claim(claim).is_err()
    {
        return false;
    }
    let Some(taken_ms) = millis(&claim.created_at) else {
        return false;
    };
    let limit = taken_ms + WORK_UNIT_CLAIM_TTL_MS as i64;
    let ends = claim
        .expires_at
        .as_deref()
        .and_then(millis)
        .unwrap_or(limit)
        .min(limit);
    created_ms + CLAIM_SKEW_MS >= taken_ms && created_ms <= ends
}

fn wallet_seal(previous: &str, link: &WalletLink, received_ms: i64) -> String {
    sha256_ref(
        json!([
            previous,
            link.computer,
            link.address,
            received_ms,
            link.signature
        ])
        .to_string()
        .as_bytes(),
    )
}

fn seal(
    previous: &str,
    job: &str,
    result: &str,
    check: &str,
    worker: (&str, u32),
    checker: (&str, u32),
    paid_ms: i64,
) -> String {
    sha256_ref(
        json!([previous, job, result, check, worker, checker, paid_ms])
            .to_string()
            .as_bytes(),
    )
}
