mod common;
use common::*;
use why_keeper::{
    atp::agent_id,
    book::*,
    network::now_ms,
    rules::{self, Recheck},
    wire,
};

fn fresh() -> Book {
    Book::in_memory(now_ms() - 60_000).unwrap()
}
/// As from the day wallet addresses are taken.
fn taking_wallets() -> Book {
    let mut book = fresh();
    book.take_wallets(true).unwrap();
    book
}
/// A new empty folder for one test. It is removed when the test ends, also when it fails.
struct Folder(std::path::PathBuf);
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
impl std::ops::Deref for Folder {
    type Target = std::path::Path;
    fn deref(&self) -> &std::path::Path {
        &self.0
    }
}
fn folder(name: &str) -> Folder {
    let folder = std::env::temp_dir().join(format!("keeper-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    Folder(folder)
}
/// One job of the example project, done by `worker` and checked: an official payment.
fn pay(book: &mut Book, worker: &libp2p::identity::Keypair, job: usize) {
    let (owner, checker) = (key(1), key(3));
    let w = work(worker, &project(&owner), job, Answer::default());
    take(book, &w);
    book.take_check(&check(&checker, &w.0, "accepted"), now_ms())
        .unwrap();
}
/// Everything in the book file that is about wallets, by name.
fn wallet_things_in(file: &std::path::Path) -> Vec<String> {
    rusqlite::Connection::open(file)
        .unwrap()
        .prepare(
            "SELECT name FROM sqlite_master
             WHERE name LIKE '%wallet%' OR sql LIKE '%wallet%' OR name = 'payments_worker'
             ORDER BY name",
        )
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}
/// What a book file holds besides the records themselves: every table, guard and
/// index as it was made, every line of `meta`, and how many rows each table has.
fn shape_of(file: &std::path::Path) -> Vec<String> {
    let db = rusqlite::Connection::open(file).unwrap();
    let list = |sql: &str| -> Vec<String> {
        db.prepare(sql)
            .unwrap()
            .query_map([], |row| row.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let mut shape = list(
        "SELECT type || ' ' || name || ' ' || coalesce(sql, '') FROM sqlite_master ORDER BY 1",
    );
    for table in list("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY 1") {
        let rows = list(&format!("SELECT CAST(count(*) AS TEXT) FROM \"{table}\""));
        shape.push(format!("{table}: {} rows", rows[0]));
    }
    shape.extend(list("SELECT key || ' = ' || value FROM meta ORDER BY 1"));
    shape
}
/// Their table with the index SQLite keeps for it, its two guards, and the index on payments.
const WALLET_THINGS: [&str; 5] = [
    "payments_worker",
    "sqlite_autoindex_wallets_1",
    "wallets",
    "wallets_fixed",
    "wallets_kept",
];
/// No word about wallets, whatever was sent.
fn quiet(book: &mut Book, wallet: impl serde::Serialize) -> bool {
    let answer = say(book, wallet);
    !answer.to_string().to_lowercase().contains("wallet")
}
/// A keeper that takes no address answers a message that names one exactly as it
/// answers the same message without it, and deals with the rest of it as ever: the
/// result the message offers is asked for. `make` gives two keepers in the same state.
fn deaf_to(make: impl Fn() -> Book, wallet: &serde_json::Value) -> bool {
    let offered = work(&key(7), &project(&key(1)), 2, Answer::default()).0;
    let answer = |named: bool| {
        let mut message = inventory(&[&offered], &[]);
        if named {
            message["payload"]["wallet"] = wallet.clone();
        }
        wire::answer(&mut make(), message, now_ms())
            .unwrap()
            .unwrap()
    };
    let (with, without) = (answer(true), answer(false));
    with == without
        && with["payload"]["accepted"] == true
        && with["payload"]["missingContributions"][0] == offered.contribution_id.as_str()
}
/// The fields of the count as it was before wallet addresses.
fn count_is_as_before(book: &Book) -> bool {
    let count = book.count(now_ms()).unwrap();
    let mut fields = count.as_object().unwrap().keys().collect::<Vec<_>>();
    fields.sort();
    fields
        == [
            "asOf",
            "computers",
            "countBegan",
            "jobsPaid",
            "lastSeal",
            "network",
            "resultsReceived",
            "totalCredits",
            "unpaid",
            "what",
        ]
        && !count.to_string().to_lowercase().contains("wallet")
}
fn credits(book: &Book, key: &libp2p::identity::Keypair) -> i64 {
    book.count(now_ms()).unwrap()["computers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["computer"] == agent_id(&key.public()))
        .map_or(0, |c| c["credits"].as_i64().unwrap())
}
fn unpaid(book: &Book) -> String {
    book.count(now_ms()).unwrap()["unpaid"].to_string()
}
fn take(book: &mut Book, w: &Work) -> Taken {
    book.take_result(&w.0, std::slice::from_ref(&w.1), now_ms())
        .unwrap()
}

#[test]
fn checked_work_is_paid_once_with_one_check() {
    let (mut book, a, b, c, d) = (fresh(), key(1), key(2), key(3), key(4));
    let p = project(&a);
    let first = work(&a, &p, 0, Answer::default());
    let second = work(&b, &p, 0, Answer::default());
    assert_eq!(take(&mut book, &first), Taken::Stored);
    assert_eq!(credits(&book, &a), 0, "not before it is checked");
    book.take_check(&check(&c, &first.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!((credits(&book, &a), credits(&book, &c)), (100, 40));
    // A second check of the same result, and the same job by another computer.
    book.take_check(&check(&d, &first.0, "accepted"), now_ms())
        .unwrap();
    take(&mut book, &second);
    book.take_check(&check(&d, &second.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!(
        (credits(&book, &a), credits(&book, &b), credits(&book, &d)),
        (100, 0, 0)
    );
    assert!(unpaid(&book).contains("already paid"));
    // Sending everything again changes nothing.
    assert_eq!(take(&mut book, &first), Taken::Skipped("already known"));
    assert_eq!(book.count(now_ms()).unwrap()["totalCredits"], 140);
    assert!(book.seals_hold().unwrap());
}

#[test]
fn first_received_wins_when_both_are_checked_late() {
    let (mut book, a, b, c) = (fresh(), key(1), key(2), key(3));
    let p = project(&a);
    let (first, second) = (
        work(&a, &p, 3, Answer::default()),
        work(&b, &p, 3, Answer::default()),
    );
    take(&mut book, &first);
    take(&mut book, &second);
    book.take_check(&check(&c, &first.0, "accepted"), now_ms())
        .unwrap();
    book.take_check(&check(&c, &second.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!((credits(&book, &a), credits(&book, &b)), (135, 0));
}

#[test]
fn an_unchecked_result_cannot_hold_up_a_job() {
    let (mut book, a, b, c) = (fresh(), key(1), key(2), key(3));
    let p = project(&a);
    let (never, done) = (
        work(&a, &p, 0, Answer::default()),
        work(&b, &p, 0, Answer::default()),
    );
    take(&mut book, &never);
    take(&mut book, &done);
    book.take_check(&check(&c, &done.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!(credits(&book, &b), 100);
    // Paid is final.
    book.take_check(&check(&c, &never.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!((credits(&book, &a), credits(&book, &b)), (0, 100));
}

#[test]
fn checking_your_own_work_or_a_refusal_pays_nobody() {
    let (mut book, a, c) = (fresh(), key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    take(&mut book, &w);
    book.take_check(&check(&a, &w.0, "accepted"), now_ms())
        .unwrap();
    book.take_check(&check(&c, &w.0, "rejected"), now_ms())
        .unwrap();
    assert_eq!(book.count(now_ms()).unwrap()["totalCredits"], 0);
    // A good check after those two still counts.
    book.take_check(&check(&c, &w.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!(credits(&book, &a), 100);
}

#[test]
fn results_without_a_readable_ai_answer_are_not_paid() {
    let cases = [
        (
            Answer {
                operator: "CYPHES source-availability guard",
                ..Default::default()
            },
            "never asked",
        ),
        (
            Answer {
                coverage_status: "abstained_source_absent",
                ..Default::default()
            },
            "never asked",
        ),
        (
            Answer {
                notes: "blah\n> CYPHES parser note: model output was not valid structured JSON: x",
                ..Default::default()
            },
            "could not be read",
        ),
        (
            Answer {
                titles: vec!["withdraw() skips fee accrual when totalSupply is zero"],
                ..Default::default()
            },
            "copied the example",
        ),
    ];
    for (answer, why) in cases {
        let (mut book, a, c) = (fresh(), key(1), key(3));
        let w = work(&a, &project(&a), 0, answer);
        take(&mut book, &w);
        book.take_check(&check(&c, &w.0, "accepted"), now_ms())
            .unwrap();
        assert_eq!(book.count(now_ms()).unwrap()["totalCredits"], 0, "{why}");
        assert!(unpaid(&book).contains(why), "{why}: {}", unpaid(&book));
    }
}

#[test]
fn a_job_with_an_unreadable_result_can_still_be_done_by_another() {
    let (mut book, a, b, c) = (fresh(), key(1), key(2), key(3));
    let p = project(&a);
    let bad = work(
        &a,
        &p,
        0,
        Answer {
            operator: "CYPHES source-availability guard",
            ..Default::default()
        },
    );
    let good = work(&b, &p, 0, Answer::default());
    for w in [&bad, &good] {
        take(&mut book, w);
        book.take_check(&check(&c, &w.0, "accepted"), now_ms())
            .unwrap();
    }
    assert_eq!((credits(&book, &a), credits(&book, &b)), (0, 100));
}

#[test]
fn numbers_a_worker_writes_about_itself_change_nothing() {
    let (mut book, a, b, c) = (fresh(), key(1), key(2), key(3));
    let p = project(&a);
    let modest = work(&a, &p, 0, Answer::default());
    let boasting = work(
        &b,
        &p,
        1,
        Answer {
            multiplier: 30.0,
            titles: vec!["Real bug"; 20],
            coverage: 50,
            ..Default::default()
        },
    );
    for w in [&modest, &boasting] {
        take(&mut book, w);
        book.take_check(&check(&c, &w.0, "accepted"), now_ms())
            .unwrap();
    }
    assert_eq!((credits(&book, &a), credits(&book, &b)), (100, 100));
}

#[test]
fn work_from_before_the_first_day_stays_out_and_is_not_asked_for_again() {
    let (a, c) = (key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    let v = check(&c, &w.0, "accepted");
    let mut book = Book::in_memory(now_ms() + 60_000).unwrap();
    assert_eq!(
        book.wanted_checks(std::slice::from_ref(&v.verification_id), 16)
            .unwrap()
            .len(),
        1
    );
    wire::answer(&mut book, bundle(&[&w], &[&v]), now_ms()).unwrap();
    assert_eq!(book.count(now_ms()).unwrap()["resultsReceived"], 0);
    assert!(book
        .wanted_checks(&[v.verification_id], 16)
        .unwrap()
        .is_empty());
    assert!(book
        .wanted_results(&[w.0.contribution_id], 16)
        .unwrap()
        .is_empty());
}

#[test]
fn tampering_false_dates_invented_jobs_and_missing_claims_are_refused() {
    let (mut book, a, b) = (fresh(), key(1), key(2));
    let w = work(&a, &project(&a), 0, Answer::default());
    // Someone else puts their name on it.
    let mut stolen = w.0.clone();
    stolen.worker_agent_id = agent_id(&b.public());
    let mut changed = w.0.clone();
    changed.notes_markdown.push('!');
    for bad in [&stolen, &changed] {
        assert_eq!(
            book.take_result(bad, std::slice::from_ref(&w.1), now_ms())
                .unwrap(),
            Taken::Skipped("bad signature or damaged")
        );
    }
    let later = resign(&a, &w.0, |r| {
        r.created_at = "2030-01-01T00:00:00.000Z".into()
    });
    assert_eq!(
        book.take_result(&later, std::slice::from_ref(&w.1), now_ms())
            .unwrap(),
        Taken::Skipped("dated in the future")
    );
    assert_eq!(
        book.take_result(&w.0, &[], now_ms()).unwrap(),
        Taken::Skipped("no valid claim for this job came with it")
    );
    let other = work(&b, &project(&b), 0, Answer::default());
    assert_eq!(
        book.take_result(&w.0, &[other.1], now_ms()).unwrap(),
        Taken::Skipped("no valid claim for this job came with it")
    );
    // None of that rubbish blocks the honest original.
    assert_eq!(take(&mut book, &w), Taken::Stored);
}

/// What is paid can never be removed, so an endless id would stay in the count.
#[test]
fn ids_no_app_would_make_are_not_taken() {
    let (mut book, a, b) = (fresh(), key(1), key(2));
    let w = work(&a, &project(&a), 0, Answer::default());
    for odd in ["x".repeat(201), "a b".into(), "a\nb".into(), "ü".into()] {
        // A dishonest worker can leave out the optional proof, which repeats the ids.
        let result = resign(&a, &w.0, |r| {
            r.cognition_proof = None;
            r.contribution_id = odd.clone();
        });
        let mut other = work(&a, &project(&a), 0, Answer::default());
        other.0 = resign(&a, &other.0, |r| {
            r.cognition_proof = None;
            r.work_unit_id = odd.clone();
        });
        let mut verdict = check(&b, &w.0, "accepted");
        verdict.verification_id = odd.clone();
        for taken in [
            book.take_result(&result, std::slice::from_ref(&w.1), now_ms()),
            book.take_result(&other.0, &[other.1], now_ms()),
            book.take_check(&verdict, now_ms()),
        ] {
            assert_eq!(taken.unwrap(), Taken::Skipped("not a usable id"));
        }
        assert!(book.wanted_results(&[odd], 16).unwrap().is_empty());
    }
    assert_eq!(take(&mut book, &w), Taken::Stored);
}

#[test]
fn only_the_seven_jobs_of_a_project_exist() {
    use why_keeper::rules::job_credits;
    assert_eq!(
        job_credits("campaign_1", "campaign_1-01-scope-mapping"),
        Some(100)
    );
    assert_eq!(
        job_credits("campaign_1", "campaign_1-06-peer-verification"),
        Some(135)
    );
    for made_up in [
        "campaign_1-08-scope-mapping",
        "campaign_1-01-scope-mapping-x",
        "campaign_2-01-scope-mapping",
        "campaign_1",
    ] {
        assert_eq!(job_credits("campaign_1", made_up), None);
    }
    // The list equals the app's own.
    let p = project(&key(1));
    for unit in why_keeper::audit_labor::default_work_units(&p) {
        assert!(job_credits(&p.campaign_id, &unit.work_unit_id).is_some());
    }
}

#[test]
fn a_check_that_comes_alone_keeps_being_asked_for_until_its_result_is_here() {
    let (mut book, a, c) = (fresh(), key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    let v = check(&c, &w.0, "accepted");
    let alone = serde_json::json!({"kind": "verification_result", "payload": {"verification": v, "allocations": []}});
    assert_eq!(
        wire::answer(&mut book, alone, now_ms()).unwrap().unwrap()["payload"]["accepted"],
        true
    );
    let asked = wire::answer(&mut book, inventory(&[], &[&v]), now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(
        asked["payload"]["missingVerifications"][0],
        v.verification_id.as_str()
    );
    wire::answer(&mut book, bundle(&[&w], &[&v]), now_ms()).unwrap();
    assert_eq!(credits(&book, &a), 100);
    let asked = wire::answer(&mut book, inventory(&[], &[&v]), now_ms())
        .unwrap()
        .unwrap();
    assert!(asked["payload"]["missingVerifications"]
        .as_array()
        .unwrap()
        .is_empty());
}

#[test]
fn one_odd_record_does_not_cost_the_rest_and_nothing_is_handed_out() {
    let (mut book, a, c) = (fresh(), key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    let v = check(&c, &w.0, "accepted");
    let mut b = bundle(&[&w], &[&v]);
    b["payload"]["contributions"]
        .as_array_mut()
        .unwrap()
        .insert(0, serde_json::json!({"odd": 1}));
    b["payload"]["verifications"]
        .as_array_mut()
        .unwrap()
        .insert(0, serde_json::json!(7));
    wire::answer(&mut book, b, now_ms()).unwrap();
    assert_eq!(credits(&book, &a), 100);
    let ask = serde_json::json!({"kind": "labor_object_request", "payload": {"contributionIds": [w.0.contribution_id]}});
    let given = wire::answer(&mut book, ask, now_ms()).unwrap().unwrap();
    assert_eq!(given["payload"]["contributions"], serde_json::json!([]));
    for junk in [
        serde_json::json!(null),
        serde_json::json!({"kind": "x"}),
        serde_json::json!({"kind": "labor_inventory", "payload": 3}),
    ] {
        assert!(wire::answer(&mut book, junk, now_ms()).unwrap().is_none());
    }
}

#[test]
fn an_id_that_never_arrives_does_not_block_the_line() {
    let mut book = fresh();
    let ids: Vec<String> = (0..40).map(|i| format!("contribution_{i}")).collect();
    let mut asked = std::collections::HashSet::new();
    for _ in 0..3 {
        asked.extend(book.wanted_results(&ids, 16).unwrap());
    }
    assert_eq!(asked.len(), 40);
}

#[test]
fn the_book_survives_a_restart_and_notices_alteration() {
    let folder = std::env::temp_dir().join(format!("keeper-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("official.sqlite3");
    let (a, c, start) = (key(1), key(3), now_ms() - 60_000);
    let w = work(&a, &project(&a), 0, Answer::default());
    {
        let mut book = Book::open(&path, start).unwrap();
        take(&mut book, &w);
        book.take_check(&check(&c, &w.0, "accepted"), now_ms())
            .unwrap();
        // A failed batch leaves nothing behind.
        let w2 = work(&a, &project(&a), 0, Answer::default());
        let _ = book.together(|b| {
            b.take_result(&w2.0, std::slice::from_ref(&w2.1), now_ms())?;
            Err::<(), _>("stop".to_string())
        });
        assert_eq!(book.count(now_ms()).unwrap()["resultsReceived"], 1);
    }
    let book = Book::open(&path, now_ms() + 9_999_999).unwrap();
    assert_eq!(book.start_ms(), start, "the first day never moves");
    assert_eq!(credits(&book, &a), 100);
    drop(book);
    let raw = rusqlite::Connection::open(&path).unwrap();
    assert!(raw
        .execute("UPDATE payments SET worker_credits = 999", [])
        .is_err());
    assert!(raw.execute("DELETE FROM payments", []).is_err());
    raw.execute_batch("DROP TRIGGER payments_fixed; UPDATE payments SET worker_credits = 999;")
        .unwrap();
    drop(raw);
    assert!(!Book::open(&path, 0).unwrap().seals_hold().unwrap());
}

fn say(book: &mut Book, wallet: impl serde::Serialize) -> serde_json::Value {
    let answer = wire::answer(book, naming(wallet), now_ms())
        .unwrap()
        .unwrap();
    assert_eq!(
        answer["payload"]["accepted"], true,
        "the rest always goes on"
    );
    answer["payload"].clone()
}

#[test]
fn a_paid_computer_names_its_wallet_once() {
    let (mut book, a, c) = (taking_wallets(), key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    take(&mut book, &w);
    assert_eq!(
        say(&mut book, link(&a, WALLET))["walletRefused"],
        "no official payment yet"
    );
    book.take_check(&check(&c, &w.0, "accepted"), now_ms())
        .unwrap();
    assert_eq!(say(&mut book, link(&a, WALLET))["walletOnRecord"], WALLET);
    // Again, and with another address: the first one stays.
    assert_eq!(say(&mut book, link(&a, WALLET))["walletOnRecord"], WALLET);
    assert_eq!(
        say(&mut book, link(&a, OTHER_WALLET))["walletOnRecord"],
        WALLET
    );
    // Checking alone does not earn one.
    assert_eq!(
        say(&mut book, link(&c, WALLET))["walletRefused"],
        "no official payment yet"
    );

    let rows = book.wallets(0, 10).unwrap();
    let count = book.count(now_ms()).unwrap();
    assert_eq!(count["walletsNamed"], 1);
    assert_eq!(count["lastWalletSeal"], rows[0]["seal"]);
    assert_eq!(rows.as_array().unwrap().len(), 1);
    assert_eq!(rows[0]["computer"], agent_id(&a.public()));
    assert_eq!(rows[0]["record"], serde_json::json!(link(&a, WALLET)));
    assert_eq!(book.wallets(1, 10).unwrap(), serde_json::json!([]));
    // It is no part of the count, which the released app reads.
    assert!(!book.count(now_ms()).unwrap().to_string().contains(WALLET));
}

#[test]
fn nobody_names_a_wallet_for_another_computer() {
    let (mut book, a, b, c) = (taking_wallets(), key(1), key(2), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    take(&mut book, &w);
    book.take_check(&check(&c, &w.0, "accepted"), now_ms())
        .unwrap();
    let mut forged = link(&b, WALLET);
    forged.computer = agent_id(&a.public());
    assert_eq!(
        say(&mut book, forged)["walletRefused"],
        "not a valid wallet record"
    );
    for junk in [
        serde_json::json!(5),
        serde_json::json!({"address": WALLET}),
        serde_json::json!([[]]),
    ] {
        assert_eq!(say(&mut book, junk)["walletRefused"], "not a wallet record");
    }
    let quiet = say(&mut book, serde_json::Value::Null);
    assert!(quiet.get("walletRefused").is_none() && quiet.get("walletOnRecord").is_none());
    assert_eq!(book.wallets(0, 10).unwrap(), serde_json::json!([]));
}

/// It is read while everybody else waits.
#[test]
fn an_endless_name_costs_no_time() {
    let (mut book, a, b) = (taking_wallets(), key(1), key(2));
    let w = work(&a, &project(&a), 0, Answer::default());
    take(&mut book, &w);
    book.take_check(&check(&b, &w.0, "accepted"), now_ms())
        .unwrap();
    let mut endless = link(&a, WALLET);
    endless.computer = format!("urn:libp2p:{}", "2".repeat(1_000_000));
    let began = std::time::Instant::now();
    assert!(endless.verify().is_err());
    say(&mut book, endless);
    assert!(began.elapsed().as_secs() < 2);
}

#[test]
fn an_address_cannot_be_changed_in_the_book() {
    let dir = folder("wallets");
    let file = dir.join("official.sqlite3");
    let (a, b, c) = (key(1), key(2), key(3));
    let mut book = Book::open(&file, now_ms() - 60_000).unwrap();
    book.take_wallets(true).unwrap();
    for (who, unit) in [(&a, 0), (&b, 1)] {
        let w = work(who, &project(&a), unit, Answer::default());
        take(&mut book, &w);
        book.take_check(&check(&c, &w.0, "accepted"), now_ms())
            .unwrap();
        say(&mut book, link(who, WALLET));
    }
    assert!(book.seals_hold().unwrap());
    let db = rusqlite::Connection::open(&file).unwrap();
    for sql in ["UPDATE wallets SET address = 'x'", "DELETE FROM wallets"] {
        assert!(db.execute(sql, []).is_err());
    }
    // Even with the guards taken out it shows.
    db.execute_batch("DROP TRIGGER wallets_fixed; DROP TRIGGER wallets_kept;")
        .unwrap();
    for (change, back) in [
        (format!("UPDATE wallets SET address = '{OTHER_WALLET}' WHERE seq = 1"), format!("UPDATE wallets SET address = '{WALLET}'")),
        ("UPDATE wallets SET received_ms = received_ms - 1 WHERE seq = 2".into(), "UPDATE wallets SET received_ms = received_ms + 1 WHERE seq = 2".into()),
        ("UPDATE wallets SET json = replace(json, 'signature\":\"', 'signature\":\"A') WHERE seq = 1".into(), "UPDATE wallets SET json = replace(json, 'signature\":\"A', 'signature\":\"') WHERE seq = 1".into()),
        ("DELETE FROM wallets WHERE seq = 1".into(), String::new()),
    ] {
        db.execute_batch(&change).unwrap();
        assert!(!book.seals_hold().unwrap(), "{change}");
        db.execute_batch(&back).unwrap();
        assert!(back.is_empty() || book.seals_hold().unwrap(), "{back}");
    }
    drop(book);
}

/// Updating the keeper must not start anything. Until it has been told to take
/// addresses it takes no notice of one, its count has the fields it had before, and
/// nothing about them is written into the book.
#[test]
fn without_its_switch_the_keeper_knows_nothing_of_wallets() {
    let dir = folder("off");
    let file = dir.join("official.sqlite3");
    let (a, b) = (key(1), key(2));
    let mut book = Book::open(&file, now_ms() - 60_000).unwrap();
    assert!(!book.takes_wallets() && !book.shows_wallets());
    pay(&mut book, &a, 0);
    let twin = || {
        let mut twin = fresh();
        pay(&mut twin, &a, 0);
        twin
    };

    // A paid computer names an address, as a changed copy of the app could. So does
    // one that was never paid, and some send what is no address at all.
    for record in [
        serde_json::json!(link(&a, WALLET)),
        serde_json::json!(link(&b, WALLET)),
        serde_json::json!(5),
        serde_json::json!({"address": WALLET}),
        serde_json::json!([[]]),
        serde_json::Value::Null,
    ] {
        assert!(quiet(&mut book, &record), "{record}");
        assert!(deaf_to(twin, &record), "{record}");
    }
    assert!(count_is_as_before(&book));
    assert!(book.seals_hold().unwrap());
    // Told to stay off, it still writes nothing of wallets into the book.
    book.take_wallets(false).unwrap();
    assert_eq!(wallet_things_in(&file), Vec::<String>::new());

    // Nothing was kept for later either: an address counts from the day it is taken.
    book.take_wallets(true).unwrap();
    assert!(book.takes_wallets() && book.shows_wallets());
    assert_eq!(wallet_things_in(&file), WALLET_THINGS);
    assert_eq!(book.count(now_ms()).unwrap()["walletsNamed"], 0);
    assert_eq!(book.count(now_ms()).unwrap()["lastWalletSeal"], "start");
    assert_eq!(say(&mut book, link(&a, WALLET))["walletOnRecord"], WALLET);
    assert_eq!(book.count(now_ms()).unwrap()["walletsNamed"], 1);
    drop(book);
}

/// Switched off after it took addresses, the keeper takes no new one and says nothing
/// of them in its answers: not to the computer whose address is on record, and not to
/// anybody else. What is on record stays public, and is still checked.
#[test]
fn switched_off_again_the_keeper_takes_no_new_address_and_keeps_the_record_public() {
    let (a, b) = (key(1), key(2));
    let make = || {
        let mut book = taking_wallets();
        pay(&mut book, &a, 0);
        pay(&mut book, &b, 1);
        assert_eq!(say(&mut book, link(&a, WALLET))["walletOnRecord"], WALLET);
        book.take_wallets(false).unwrap();
        book
    };
    let mut book = make();
    assert!(!book.takes_wallets() && book.shows_wallets());
    let rows = book.wallets(0, 10).unwrap();
    let count = book.count(now_ms()).unwrap();
    assert_eq!(count["walletsNamed"], 1);
    assert_eq!(count["lastWalletSeal"], rows[0]["seal"]);

    for record in [
        serde_json::json!(link(&a, WALLET)),
        serde_json::json!(link(&a, OTHER_WALLET)),
        serde_json::json!(link(&b, OTHER_WALLET)),
        serde_json::json!(5),
        serde_json::Value::Null,
    ] {
        assert!(quiet(&mut book, &record), "{record}");
        assert!(deaf_to(make, &record), "{record}");
    }
    // Nothing was added, and what is on record still shows and is still checked.
    assert_eq!(book.wallets(0, 10).unwrap(), rows);
    assert_eq!(book.count(now_ms()).unwrap()["walletsNamed"], 1);
    assert_eq!(
        book.count(now_ms()).unwrap()["lastWalletSeal"],
        count["lastWalletSeal"]
    );
    assert!(book.seals_hold().unwrap());

    book.take_wallets(true).unwrap();
    assert_eq!(book.wallets(0, 10).unwrap(), rows);
    // The address that came while it was off was not kept. It is taken when it comes again.
    assert_eq!(
        say(&mut book, link(&b, OTHER_WALLET))["walletOnRecord"],
        OTHER_WALLET
    );
    assert_eq!(book.count(now_ms()).unwrap()["walletsNamed"], 2);
}

#[test]
fn the_wallet_setting_is_on_or_off_and_nothing_else() {
    let said = |text: &str| wallets_setting(Some(std::ffi::OsStr::new(text)));
    assert_eq!(wallets_setting(None), Ok(None));
    // Empty is the same as left out, as for every other setting.
    for nothing in ["", " ", "\t\r\n"] {
        assert_eq!(said(nothing), Ok(None), "{nothing:?}");
    }
    for on in ["on", " on ", "on\n", "\ton\r\n"] {
        assert_eq!(said(on), Ok(Some(true)), "{on:?}");
    }
    for off in ["off", " off", "off\n"] {
        assert_eq!(said(off), Ok(Some(false)), "{off:?}");
    }
    for mistake in [
        "On",
        "ON",
        "Off",
        "OFF",
        "true",
        "false",
        "1",
        "0",
        "yes",
        "no",
        "on!",
        "o n",
        "\"on\"",
        "on # from Monday",
        // A space that is not a plain one, and a sign that takes no room.
        "on\u{a0}",
        "on\u{200b}",
    ] {
        assert!(said(mistake).is_err(), "{mistake:?}");
    }
    // Not even readable as text: a mistake, and not the same as left out.
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        for bytes in [&b"on\xA0"[..], &b"\xFF"[..]] {
            assert!(wallets_setting(Some(std::ffi::OsStr::from_bytes(bytes))).is_err());
        }
    }
}

/// How the keeper itself opens its book, whatever it goes on to do.
#[test]
fn the_keeper_opens_its_book_only_with_a_clear_word_about_wallets() {
    let said = |text: &'static str| Some(std::ffi::OsStr::new(text));
    let dir = folder("start");
    let file = dir.join("data").join("official.sqlite3");
    let start = now_ms() - 60_000;
    let a = key(1);

    // A mistake leaves no trace: no book and not even its folder, so a start that
    // fails does not set the day the count begins.
    assert!(Book::for_keeper(&file, start, said("yes")).is_err());
    assert!(!file.parent().unwrap().exists());

    // Without a word it has never heard of wallets, and the book stays as it was.
    let mut book = Book::for_keeper(&file, start, None).unwrap();
    assert!(!book.takes_wallets() && !book.shows_wallets() && count_is_as_before(&book));
    pay(&mut book, &a, 0);
    assert!(quiet(&mut book, link(&a, WALLET)));
    drop(book);
    assert!(Book::for_keeper(&file, start, said("off")).is_ok());
    assert_eq!(
        wallet_things_in(&file),
        Vec::<String>::new(),
        "off, the keeper leaves the book as it was"
    );
    // Not a table, not a guard, not one line more than a book that was only ever
    // opened plainly and paid the same job.
    let plain = dir.join("plain.sqlite3");
    let mut twin = Book::open(&plain, start).unwrap();
    pay(&mut twin, &a, 0);
    drop(twin);
    assert_eq!(shape_of(&file), shape_of(&plain));

    // A book from before, with payments in it, takes addresses from the day it is told to.
    let book = Book::for_keeper(&file, start, said("on")).unwrap();
    assert!(book.takes_wallets() && book.shows_wallets());
    assert_eq!(wallet_things_in(&file), WALLET_THINGS);
    drop(book);

    // From that day it does not open without a word, even before the first address
    // is on record. A start that forgot the setting would otherwise stop the taking
    // in silence.
    for forgotten in [None, said(""), said(" ")] {
        let error = Book::for_keeper(&file, start, forgotten).err().unwrap();
        assert!(error.contains("KEEPER_WALLETS"), "{error}");
    }
    let mut book = Book::for_keeper(&file, start, said("on")).unwrap();
    assert_eq!(say(&mut book, link(&a, WALLET))["walletOnRecord"], WALLET);
    drop(book);

    // Off has to be said. Then no new address is taken, and the record stays public.
    let mut book = Book::for_keeper(&file, start, said("off")).unwrap();
    assert!(!book.takes_wallets() && book.shows_wallets());
    assert_eq!(book.count(now_ms()).unwrap()["walletsNamed"], 1);
    assert!(quiet(&mut book, link(&a, WALLET)));
    drop(book);

    // A guard or the index that went missing is made again at the next start,
    // whatever the setting says.
    rusqlite::Connection::open(&file)
        .unwrap()
        .execute_batch(
            "DROP TRIGGER wallets_fixed; DROP TRIGGER wallets_kept; DROP INDEX payments_worker",
        )
        .unwrap();
    assert_eq!(wallet_things_in(&file).len(), 2);
    drop(Book::for_keeper(&file, start, said("off")).unwrap());
    assert_eq!(wallet_things_in(&file), WALLET_THINGS);

    // An altered address stops it, whatever the setting says.
    rusqlite::Connection::open(&file)
        .unwrap()
        .execute_batch(&format!(
            "DROP TRIGGER wallets_fixed; UPDATE wallets SET address = '{OTHER_WALLET}'"
        ))
        .unwrap();
    for setting in [said("on"), said("off")] {
        let error = Book::for_keeper(&file, start, setting).err().unwrap();
        assert!(error.contains("altered"), "{error}");
    }
}

/// An altered payment stops the keeper as it opens its book: with any setting, and
/// with none, which is how it runs today.
#[test]
fn an_altered_payment_stops_the_keeper_whatever_it_was_told_about_wallets() {
    let said = |text: &'static str| Some(std::ffi::OsStr::new(text));
    let start = now_ms() - 60_000;
    for (name, before, now) in [
        ("none", None, None),
        ("off", None, said("off")),
        ("on", None, said("on")),
        ("on-then-off", said("on"), said("off")),
        ("on-then-on", said("on"), said("on")),
    ] {
        let dir = folder(&format!("altered-{name}"));
        let file = dir.join("official.sqlite3");
        let mut book = Book::for_keeper(&file, start, before).unwrap();
        pay(&mut book, &key(1), 0);
        drop(book);
        assert!(
            Book::for_keeper(&file, start, now.or(before)).is_ok(),
            "{name}"
        );
        rusqlite::Connection::open(&file)
            .unwrap()
            .execute_batch(
                "DROP TRIGGER payments_fixed;
                 UPDATE payments SET worker_credits = worker_credits + 1",
            )
            .unwrap();
        let error = Book::for_keeper(&file, start, now.or(before))
            .err()
            .expect(name);
        assert!(error.contains("altered"), "{name}: {error}");
    }
}

/// The setting reaches the keeper as it starts. `count` prints the count and ends: it
/// opens no connection and makes no key.
#[test]
fn the_keeper_reads_its_wallet_setting_as_it_starts() {
    let dir = folder("setting");
    let count = |data: &std::path::Path, setting: Option<&std::ffi::OsStr>| {
        let mut keeper = std::process::Command::new(env!("CARGO_BIN_EXE_why-keeper"));
        keeper.arg("count").env_clear().env("KEEPER_DATA_DIR", data);
        if let Some(setting) = setting {
            keeper.env("KEEPER_WALLETS", setting);
        }
        let done = keeper.output().unwrap();
        (
            done.status.success(),
            String::from_utf8_lossy(&done.stdout).to_string(),
        )
    };
    let said = |text: &'static str| Some(std::ffi::OsStr::new(text));
    let data = dir.join("data");

    // A mistake stops it before it says anything, and before it makes anything.
    for mistake in [said("yes"), said("ON"), said("0")] {
        let (started, count) = count(&data, mistake);
        assert!(!started && count.is_empty(), "{mistake:?}: {count}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let (started, count) = count(&data, Some(std::ffi::OsStr::from_bytes(b"on\xA0")));
        assert!(!started && count.is_empty(), "{count}");
    }
    assert!(!data.exists());

    for off in [None, said(""), said("off")] {
        let (started, count) = count(&data, off);
        assert!(
            started && count.contains("jobsPaid") && !count.contains("allet"),
            "{off:?}: {count}"
        );
    }
    let (started, said_on) = count(&data, said("on"));
    assert!(
        started && said_on.contains("\"walletsNamed\": 0"),
        "{said_on}"
    );
    // From then on the book wants a word, and off no longer hides the record.
    let (started, forgotten) = count(&data, None);
    assert!(!started && forgotten.is_empty(), "{forgotten}");
    let (started, said_off) = count(&data, said("off"));
    assert!(
        started && said_off.contains("\"walletsNamed\": 0"),
        "{said_off}"
    );
    assert!(!data.join("keeper.key").exists());
}

#[test]
fn an_answer_counts_when_only_near_ties_differ() {
    let found = |same: u32, gaps: Vec<f64>, end: f64| Recheck {
        same,
        misses: (0..).zip(gaps).collect(),
        end,
    };
    let good = |found: Recheck| rules::genuine(&found);
    assert!(good(found(300, vec![], 0.0)));
    assert!(good(found(1, vec![], 0.0)));
    // Two words that were almost equally likely, and an end that was a near thing.
    assert!(good(found(300, vec![0.0, 0.4, 2.0], 2.0)));
    // One clear miss is enough: the model may only have gone on with somebody else's text.
    for gap in [2.1, 99.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(!good(found(699, vec![gap], 0.0)), "{gap}");
        assert!(!good(found(699, vec![], gap)), "{gap}");
    }
    // Too many near ties are another model's hand.
    assert!(good(found(277, vec![1.0; 23], 0.0)));
    assert!(!good(found(276, vec![1.0; 24], 0.0)));
}
