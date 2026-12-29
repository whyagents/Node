//! The job desk: who gets which job, what is checked again, and what is paid.
mod common;
use common::{check, key, project, rename, resign, work, Answer};
use libp2p::identity::Keypair;
use serde_json::{json, Value};
use why_keeper::{
    atp::{agent_id, sign_canonical},
    audit_labor::sha256_ref,
    book::Book,
    desk::{self, Desk, Standing, HOLD_MS, JOB_CREDITS, MODEL_DIGEST, TRIAL},
    wire::NETWORK_ID,
};

const NOW: i64 = 1_800_000_000_000;
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

fn name(who: &Keypair) -> String {
    agent_id(&who.public())
}

fn references() -> [Keypair; 2] {
    [key(101), key(102)]
}

/// A book with an open desk, `jobs` jobs, and a draw that always gives `draw`.
fn open(jobs: usize, draw: f64) -> Book {
    let mut book = Book::in_memory(NOW - DAY).unwrap();
    let mut desk = Desk::new(NOW, references().iter().map(name).collect()).unwrap();
    desk.draw = Box::new(move || draw);
    book.desk = Some(desk);
    add(&mut book, 0..jobs);
    book
}

fn add(book: &mut Book, which: std::ops::Range<usize>) -> usize {
    let lines: Vec<String> = which
        .map(|n| json!({ "source": { "path": n }, "text": format!("job {n}") }).to_string())
        .collect();
    book.add_jobs(lines.iter().map(String::as_str)).unwrap()
}

fn signed(who: &Keypair, mut message: Value) -> Value {
    message["network"] = json!(NETWORK_ID);
    message["computer"] = json!(name(who));
    let signature = sign_canonical(who, &message).unwrap();
    message["signature"] = json!(signature);
    message
}

fn say(book: &mut Book, who: &Keypair, message: Value, now: i64) -> Value {
    let message = signed(who, message);
    book.together(|book| desk::answer(book, &message, now))
        .unwrap()
}

fn next(book: &mut Book, who: &Keypair, now: i64) -> Value {
    say(
        book,
        who,
        json!({ "what": "next", "model": MODEL_DIGEST }),
        now,
    )
}

fn written(job: &str) -> Value {
    json!({ "what": "answer", "job": job, "text": "What it does", "pieces": [4, 3, 5], "ended": "stop" })
}

/// Take a job and answer it. Gives the job's id.
fn earn(book: &mut Book, who: &Keypair, now: i64) -> String {
    let job = next(book, who, now)["job"]["id"]
        .as_str()
        .expect("a job")
        .to_string();
    let answer = written(&job);
    assert_eq!(say(book, who, answer, now)["say"], "thanks");
    job
}

fn found(good: bool) -> Value {
    let misses = if good {
        json!([])
    } else {
        json!([[0, 99.0], [9, 99.0], [20, 12.0], [31, 99.0]])
    };
    json!({ "same": 120, "misses": misses, "end": 0.0 })
}

/// Let a reference computer check everything that waits for it.
fn recheck_all(
    book: &mut Book,
    reference: &Keypair,
    good: impl Fn(&Value) -> bool,
    now: i64,
) -> usize {
    let mut done = 0;
    loop {
        let task = next(book, reference, now);
        if task["say"] != "recheck" {
            return done;
        }
        let result = json!({ "what": "recheck", "answer": task["answer"]["id"], "found": found(good(&task)) });
        assert_eq!(say(book, reference, result, now)["say"], "thanks");
        done += 1;
    }
}

fn credits(book: &Book, who: &Keypair, now: i64) -> i64 {
    book.count(now).unwrap()["computers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| entry["computer"] == name(who))
        .map_or(0, |entry| entry["credits"].as_i64().unwrap())
}

fn payments(book: &Book) -> usize {
    book.payments(0, 10_000).unwrap().as_array().unwrap().len()
}

#[test]
fn the_desk_is_closed_until_its_day() {
    let worker = key(1);
    let mut book = Book::in_memory(NOW).unwrap();
    add(&mut book, 0..1);
    assert_eq!(next(&mut book, &worker, NOW)["say"], "closed");
    assert!(book.count(NOW).unwrap()["desk"].is_null());
    let mut book = open(1, 1.0);
    let early = next(&mut book, &worker, NOW - 1);
    assert_eq!(early["say"], "closed");
    assert_eq!(early["opens"], "2027-01-15T08:00:00.000Z");
    assert_eq!(next(&mut book, &worker, NOW)["say"], "job");
}

#[test]
fn a_desk_needs_two_real_reference_computers() {
    let [a, b] = references();
    assert!(Desk::new(NOW, vec![]).is_err());
    assert!(Desk::new(NOW, vec![name(&a)]).is_err());
    assert!(Desk::new(NOW, vec![name(&a), name(&a)]).is_err());
    assert!(Desk::new(NOW, vec![name(&a), "urn:libp2p:nobody".into()]).is_err());
    assert!(Desk::new(NOW, vec![name(&a), name(&b)]).is_ok());
}

#[test]
fn every_job_goes_to_one_computer_and_is_answered_once() {
    let (a, b) = (key(1), key(2));
    let mut book = open(2, 1.0);
    let first = next(&mut book, &a, NOW);
    assert_eq!(
        first["job"]["id"],
        sha256_ref(first["job"]["text"].as_str().unwrap().as_bytes())
    );
    // Asking again gives the same job, and never a second one.
    assert_eq!(next(&mut book, &a, NOW + MINUTE)["job"], first["job"]);
    let second = next(&mut book, &b, NOW);
    assert_ne!(second["job"]["id"], first["job"]["id"]);
    assert_eq!(next(&mut book, &key(3), NOW)["say"], "wait");

    let answer = |job: &Value| written(job["job"]["id"].as_str().unwrap());
    // Not theirs, and not twice. The very same message may come again when the thanks got lost.
    assert_eq!(say(&mut book, &b, answer(&first), NOW)["say"], "refused");
    assert_eq!(say(&mut book, &a, answer(&first), NOW)["say"], "thanks");
    assert_eq!(say(&mut book, &a, answer(&first), NOW)["say"], "thanks");
    assert_eq!(book.standing(&name(&a)).unwrap().held, 1);
    let mut another = answer(&first);
    another["text"] = json!("What it did.");
    assert_eq!(say(&mut book, &a, another, NOW)["say"], "refused");

    // Not answered in time: another computer gets it, and the first is too late.
    let late = NOW + 31 * MINUTE;
    assert_eq!(
        next(&mut book, &key(3), late)["job"]["id"],
        second["job"]["id"]
    );
    assert_eq!(say(&mut book, &b, answer(&second), late)["say"], "refused");
    assert_eq!(
        say(&mut book, &key(3), answer(&second), late)["say"],
        "thanks"
    );
    // Late but nobody else took it: still good.
    assert_eq!(add(&mut book, 2..3), 1);
    let third = next(&mut book, &b, late);
    assert_eq!(
        say(&mut book, &b, answer(&third), late + DAY)["say"],
        "thanks"
    );
    // The same text is not added again.
    assert_eq!(add(&mut book, 0..4), 1);
}

#[test]
fn only_signed_and_usable_messages_are_taken() {
    let a = key(1);
    let mut book = open(1, 1.0);
    let good = written(next(&mut book, &a, NOW)["job"]["id"].as_str().unwrap());
    let mut bad = vec![
        json!({}),
        json!([]),
        json!("next"),
        signed(&key(2), good.clone()),
    ];
    // Changed after signing, signed by somebody else, for another network.
    let mut changed = signed(&a, good.clone());
    changed["text"] = json!("y");
    let mut foreign = signed(&key(2), good.clone());
    foreign["computer"] = json!(name(&a));
    let mut elsewhere = good.clone();
    elsewhere["network"] = json!("another");
    elsewhere["computer"] = json!(name(&a));
    elsewhere["signature"] = json!(sign_canonical(&a, &elsewhere).unwrap());
    bad.extend([changed, foreign, elsewhere]);
    for (field, value) in [
        ("text", json!("  ")),
        ("text", json!("What it does more")),
        ("pieces", json!([4, 3])),
        ("pieces", json!([4, 3, 0, 5])),
        ("pieces", json!([4, 3, 6, -1])),
        ("pieces", json!("4, 3, 5")),
        // The sum of these is 12 as well, once it has run over.
        ("pieces", json!([u64::MAX, 13])),
        // Anything else in a message would be stored and shown.
        ("note", json!("x")),
        ("pieces", Value::Null),
        // Whoever says the limit was reached has to show as many pieces.
        ("ended", json!("length")),
        ("text", json!(7)),
        ("ended", json!("load")),
        ("job", json!("job 1")),
        ("what", json!("other")),
        ("what", json!("recheck")),
    ] {
        let mut message = good.clone();
        message[field] = value;
        bad.push(signed(&a, message));
    }
    for message in bad {
        assert_eq!(
            desk::answer(&mut book, &message, NOW).unwrap()["say"],
            "refused",
            "{message}"
        );
    }
    let takes = |text: String, pieces: Vec<usize>, ended: &str| {
        // A new book every time, so that only the answer decides.
        let mut book = open(1, 1.0);
        next(&mut book, &a, NOW);
        let mut answer = good.clone();
        (answer["text"], answer["pieces"], answer["ended"]) =
            (json!(text), json!(pieces), json!(ended));
        say(&mut book, &a, answer, NOW)["say"] == "thanks"
    };
    assert!(takes("x".repeat(700), vec![1; 700], "length"));
    // Whoever says the limit was reached has to show as many pieces, not as many letters.
    assert!(!takes("x".repeat(700), vec![4; 175], "length"));
    assert!(!takes("x".repeat(701), vec![1; 701], "length"));
    assert!(!takes("x".repeat(701), vec![1; 701], "stop"));
    // No piece is longer than the longest in the model's vocabulary, and no answer than 16 KB.
    assert!(takes("x".repeat(128), vec![128], "stop"));
    assert!(!takes("x".repeat(129), vec![129], "stop"));
    assert!(takes("x".repeat(16 * 1024), vec![128; 128], "stop"));
    assert!(!takes("x".repeat(16 * 1024 + 128), vec![128; 129], "stop"));
    // A letter may take the model several pieces, which arrive as one.
    assert!(takes("🦀".repeat(175), vec![4; 175], "length"));
    assert!(takes(
        "🦀".repeat(174) + "x",
        [vec![4; 174], vec![1]].concat(),
        "length"
    ));
    assert!(!takes("🦀".repeat(174), vec![4; 174], "length"));
    assert!(!takes("🦀".repeat(2), vec![4, 2, 2], "stop"));
}

#[test]
fn only_computers_with_the_agreed_model_get_something_to_do() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(1, 1.0);
    for who in [&a, &r] {
        for message in [
            json!({ "what": "next" }),
            json!({ "what": "next", "model": "another" }),
        ] {
            let reply = say(&mut book, who, message, NOW);
            assert_eq!(
                (&reply["say"], &reply["model"]["digest"]),
                (&json!("model"), &json!(MODEL_DIGEST))
            );
        }
    }
    // Nobody was given the job meanwhile.
    assert_eq!(next(&mut book, &key(2), NOW)["say"], "job");
}

#[test]
fn the_draw_is_fair() {
    let mut desk = Desk::new(NOW, references().iter().map(name).collect()).unwrap();
    let mut tenths = [0; 10];
    for _ in 0..20_000 {
        tenths[((desk.draw)() * 10.0) as usize] += 1;
    }
    assert!(
        tenths.iter().all(|times| (1_700..2_300).contains(times)),
        "{tenths:?}"
    );
}

#[test]
fn pay_comes_after_a_week_and_ten_rechecks() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(30, 1.0);
    for n in 0..TRIAL - 1 {
        earn(&mut book, &a, NOW + n);
    }
    assert_eq!(recheck_all(&mut book, &r, |_| true, NOW + MINUTE), 9);
    let week = NOW + HOLD_MS + MINUTE;
    // Nine are not ten.
    assert_eq!(book.settle(week).unwrap(), 0);
    let tenth = earn(&mut book, &a, NOW + 2 * MINUTE);
    assert_eq!(recheck_all(&mut book, &r, |_| true, NOW + 2 * MINUTE), 1);
    // The first nine are due; the tenth is a minute short of its week.
    assert_eq!(book.settle(NOW + HOLD_MS - 1).unwrap(), 0);
    let held = book.count(week).unwrap()["desk"]["onHold"][0].clone();
    assert_eq!(held, json!({ "computer": name(&a), "credits": 1000 }));
    assert_eq!(book.settle(week).unwrap(), 9);
    assert_eq!(book.settle(week).unwrap(), 0);
    assert_eq!(book.settle(week + MINUTE).unwrap(), 1);
    assert_eq!(credits(&book, &a, week), 10 * i64::from(JOB_CREDITS));
    assert!(book.seals_hold().unwrap());
    let rows = book.payments(0, 100).unwrap();
    assert_eq!(rows[9]["job"], tenth.as_str());
    assert_eq!(
        (&rows[9]["checker"], &rows[9]["checkerCredits"]),
        (&json!(""), &json!(0))
    );
    // Nobody but the worker is on the list, and nothing is on hold any more.
    let count = book.count(week).unwrap();
    assert_eq!(count["computers"].as_array().unwrap().len(), 1);
    assert_eq!(count["desk"]["onHold"], json!([]));
}

#[test]
fn an_answer_is_shown_to_nobody_before_it_is_settled() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(10, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    let mut ids = vec![];
    let ids_seen = std::cell::RefCell::new(&mut ids);
    recheck_all(
        &mut book,
        &r,
        |task| {
            ids_seen
                .borrow_mut()
                .push(task["answer"]["id"].as_str().unwrap().to_string());
            true
        },
        NOW,
    );
    assert!(book.evidence(&ids[0]).unwrap().is_none());
    book.settle(NOW + HOLD_MS).unwrap();
    let evidence = book.evidence(&ids[0]).unwrap().unwrap();
    assert_eq!(evidence["state"], "paid");
    assert_eq!(evidence["source"], json!({ "path": 0 }));
    assert_eq!(evidence["answer"]["computer"], name(&a));
    assert_eq!(evidence["rechecks"][0]["computer"], name(&r));
    assert!(book.evidence("sha256:none").unwrap().is_none());
}

#[test]
fn the_more_is_held_the_rarer_the_checks() {
    let share = |held, passed| Standing { held, passed }.share();
    assert_eq!(share(5_000, TRIAL - 1), 1.0);
    assert_eq!(share(0, TRIAL), 1.0);
    assert_eq!(share(2, TRIAL), 1.0);
    assert_eq!(share(14, TRIAL), 0.2);
    assert_eq!(share(5_000, TRIAL), 0.03);

    // The draw decides. Ten are held, so the share is 3 in 11: just below it the next
    // answer is checked, just above it is not.
    for (draw, expected) in [(0.272, 1), (0.273, 0)] {
        let (a, [r, _]) = (key(1), references());
        let mut book = open(30, draw);
        for _ in 0..TRIAL {
            earn(&mut book, &a, NOW);
        }
        assert_eq!(recheck_all(&mut book, &r, |_| true, NOW), TRIAL as usize);
        earn(&mut book, &a, NOW);
        assert_eq!(recheck_all(&mut book, &r, |_| true, NOW), expected);
    }
}

#[test]
fn one_reference_computer_alone_takes_nothing_away() {
    let (a, [r, s]) = (key(1), references());
    let mut book = open(30, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    let first = |task: &Value| task["job"]["text"] != "job 0";
    assert_eq!(recheck_all(&mut book, &r, first, NOW), 10);
    // Doubted, not decided: nothing of this computer is paid meanwhile.
    assert_eq!(book.settle(NOW + HOLD_MS).unwrap(), 0);
    assert_eq!(book.standing(&name(&a)).unwrap().held, 10);
    // The second computer sees only the doubted one, and clears it.
    assert_eq!(recheck_all(&mut book, &s, |_| true, NOW + DAY), 1);
    assert_eq!(book.settle(NOW + HOLD_MS).unwrap(), 10);
}

#[test]
fn a_failed_answer_costs_half_of_what_is_on_hold_and_a_new_trial() {
    let (a, b, [r, s]) = (key(1), key(2), references());
    let mut book = open(100, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
        earn(&mut book, &b, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    for _ in 0..29 {
        earn(&mut book, &a, NOW + DAY);
    }
    // One answer that did not come from the agreed model, and it is drawn.
    book.desk.as_mut().unwrap().draw = Box::new(|| 0.0);
    let bad = earn(&mut book, &a, NOW + DAY);
    book.desk.as_mut().unwrap().draw = Box::new(|| 1.0);
    let good = |task: &Value| task["job"]["id"] != bad.as_str();
    assert_eq!(recheck_all(&mut book, &r, good, NOW + DAY), 1);
    assert_eq!(
        book.standing(&name(&a)).unwrap(),
        Standing {
            held: 40,
            passed: 10
        }
    );
    // The second reference computer agrees.
    assert_eq!(recheck_all(&mut book, &s, good, NOW + DAY), 1);
    assert_eq!(
        book.standing(&name(&a)).unwrap(),
        Standing {
            held: 19,
            passed: 0
        }
    );
    let count = book.count(NOW + DAY).unwrap();
    assert_eq!(count["desk"]["failed"].as_array().unwrap().len(), 1);
    assert_eq!(count["desk"]["failed"][0]["computer"], name(&a));
    // Anybody can look at the answer that failed.
    let failed = count["desk"]["failed"][0]["answer"].as_str().unwrap();
    let evidence = book.evidence(failed).unwrap().unwrap();
    assert_eq!(
        (&evidence["state"], &evidence["answer"]["job"]),
        (&json!("failed"), &json!(bad))
    );
    assert_eq!(evidence["rechecks"].as_array().unwrap().len(), 2);
    assert_eq!(
        count["desk"]["failed"][0]["creditsLost"],
        20 * i64::from(JOB_CREDITS)
    );
    assert_eq!(
        count["desk"]["onHold"][0],
        json!({ "computer": name(&a), "credits": 1900 })
    );

    // The other computer is paid as before. This one waits until ten more were found good.
    assert_eq!(book.settle(NOW + DAY + HOLD_MS).unwrap(), 10);
    assert_eq!(
        (credits(&book, &a, NOW), credits(&book, &b, NOW)),
        (0, 1000)
    );
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW + 2 * DAY);
    }
    assert_eq!(recheck_all(&mut book, &r, |_| true, NOW + 2 * DAY), 10);
    assert_eq!(book.settle(NOW + 2 * DAY + HOLD_MS).unwrap(), 29);
    assert_eq!(credits(&book, &a, NOW), 2900);
}

#[test]
fn what_was_paid_is_never_lost() {
    let (a, [r, s]) = (key(1), references());
    let mut book = open(100, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    let week = NOW + HOLD_MS;
    assert_eq!(book.settle(week).unwrap(), 10);
    // Nothing is on hold when the next one comes in, so it is checked again for certain.
    let bad = earn(&mut book, &a, week);
    for _ in 0..19 {
        earn(&mut book, &a, week);
    }
    let good = |task: &Value| task["job"]["id"] != bad.as_str();
    recheck_all(&mut book, &r, good, week);
    recheck_all(&mut book, &s, good, week);
    assert_eq!(book.standing(&name(&a)).unwrap().held, 9);
    assert_eq!(credits(&book, &a, week), 1000);
}

#[test]
fn nothing_is_paid_while_the_reference_computers_are_away() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(40, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    // One more is drawn just before the first ten are due, and nobody looks at it.
    book.desk.as_mut().unwrap().draw = Box::new(|| 0.0);
    earn(&mut book, &a, NOW + HOLD_MS - 1);
    assert_eq!(book.settle(NOW + HOLD_MS + DAY).unwrap(), 0);
    recheck_all(&mut book, &r, |_| true, NOW + HOLD_MS + DAY);
    // The next one was drawn after they were due. It holds up only what is due later.
    earn(&mut book, &a, NOW + HOLD_MS + 1);
    assert_eq!(book.settle(NOW + HOLD_MS + DAY).unwrap(), 10);
    assert_eq!(book.settle(NOW + 3 * HOLD_MS).unwrap(), 0);
    recheck_all(&mut book, &r, |_| true, NOW + 3 * HOLD_MS);
    assert_eq!(book.settle(NOW + 3 * HOLD_MS).unwrap(), 2);
}

#[test]
fn a_closed_desk_pays_nothing() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(TRIAL as usize, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    let desk = book.desk.take();
    assert_eq!(book.settle(NOW + HOLD_MS).unwrap(), 0);
    book.desk = desk;
    assert_eq!(book.settle(NOW + HOLD_MS).unwrap(), 10);
}

#[test]
fn a_computer_waits_until_its_answers_are_looked_at() {
    let (a, [r, _]) = (key(1), references());
    let mut book = open(200, 1.0);
    // The oldest one that waits, and twenty more.
    for _ in 0..21 {
        earn(&mut book, &a, NOW);
    }
    assert_eq!(next(&mut book, &a, NOW)["say"], "wait");
    recheck_all(&mut book, &r, |_| true, NOW);
    // Whoever has more on hold can go further: here as many as were there before.
    book.desk.as_mut().unwrap().draw = Box::new(|| 1.0);
    for _ in 0..19 {
        earn(&mut book, &a, NOW);
    }
    book.desk.as_mut().unwrap().draw = Box::new(|| 0.0);
    earn(&mut book, &a, NOW);
    book.desk.as_mut().unwrap().draw = Box::new(|| 1.0);
    for _ in 0..40 {
        earn(&mut book, &a, NOW);
    }
    assert_eq!(book.standing(&name(&a)).unwrap().held, 81);
    assert_eq!(next(&mut book, &a, NOW)["say"], "wait");
    recheck_all(&mut book, &r, |_| true, NOW);
    assert_eq!(next(&mut book, &a, NOW)["say"], "job");
}

#[test]
fn known_computers_are_checked_before_new_names() {
    let (known, [r, _]) = (key(1), references());
    let mut book = open(100, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &known, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    for n in 0..20 {
        earn(&mut book, &key(10 + n), NOW);
    }
    book.desk.as_mut().unwrap().draw = Box::new(|| 0.0);
    let job = earn(&mut book, &known, NOW);
    assert_eq!(next(&mut book, &r, NOW)["job"]["id"], job.as_str());
}

/// Whoever takes the settings away, or loses them, must not bring the old rules back.
#[test]
fn once_open_the_old_rules_never_pay_again() {
    let (a, c) = (key(1), key(3));
    let campaign = project(&a);
    let now = chrono::Utc::now().timestamp_millis();
    let file = std::env::temp_dir().join(format!("why-desk-{}.sqlite", uuid::Uuid::new_v4()));
    let desk = |from| Some(Desk::new(from, references().iter().map(name).collect()).unwrap());
    let mut book = Book::open(&file, now - DAY).unwrap();
    // Only announced: nothing is written down yet.
    book.desk = desk(now + DAY);
    book.settle(now).unwrap();
    book.desk = desk(now - MINUTE);
    book.settle(now).unwrap();
    drop(book);
    for settings in [None, desk(now + 30 * DAY), desk(now - MINUTE)] {
        let mut book = Book::open(&file, now - DAY).unwrap();
        book.desk = settings;
        let done = work(&a, &campaign, 0, Answer::default());
        book.take_result(&done.0, std::slice::from_ref(&done.1), now)
            .unwrap();
        book.take_check(&check(&c, &done.0, "accepted"), now)
            .unwrap();
        book.settle(now).unwrap();
        assert_eq!(payments(&book), 0);
    }
    std::fs::remove_file(file).unwrap();
}

#[test]
fn nobody_can_hide_an_answer_behind_a_result_of_the_same_name() {
    let (a, b, [r, _]) = (key(1), key(2), references());
    let mut book = open(TRIAL as usize, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    book.settle(NOW + HOLD_MS).unwrap();
    let paid = book.payments(0, 1).unwrap()[0]["result"]
        .as_str()
        .unwrap()
        .to_string();
    let old = work(&b, &project(&b), 0, Answer::default());
    let same_name = resign(&b, &old.0, |result| {
        result.cognition_proof = None;
        result.contribution_id = paid.clone();
    });
    book.take_result(&same_name, std::slice::from_ref(&old.1), NOW + HOLD_MS)
        .unwrap();
    let evidence = book.evidence(&paid).unwrap().unwrap();
    assert_eq!(evidence["answer"]["computer"], name(&a));
}

/// Before the opening, somebody has old-style work paid under the ids that the payment of
/// their own answers will need. Ids are chosen by the sender, and a payment stays for ever.
#[test]
fn a_payment_that_fails_stops_no_other() {
    let (a, b, c, [r, _]) = (key(1), key(2), key(3), references());
    let now = chrono::Utc::now().timestamp_millis();
    let mut book = Book::in_memory(now - DAY).unwrap();
    let mut desk = Desk::new(now, references().iter().map(name).collect()).unwrap();
    desk.draw = Box::new(|| 1.0);
    book.desk = Some(desk);
    add(&mut book, 0..20);
    let id = |job: &str| {
        let answer = signed(&a, written(&sha256_ref(job.as_bytes())));
        sha256_ref(answer.to_string().as_bytes())
    };
    let campaign = project(&a);
    let old = work(&a, &campaign, 0, Answer::default());
    let same_result = resign(&a, &old.0, |result| {
        result.cognition_proof = None;
        result.contribution_id = id("job 0");
    });
    book.take_result(&same_result, std::slice::from_ref(&old.1), now - 1)
        .unwrap();
    book.take_check(&check(&c, &same_result, "accepted"), now - 1)
        .unwrap();
    let old = work(&a, &campaign, 1, Answer::default());
    book.take_result(&old.0, std::slice::from_ref(&old.1), now - 1)
        .unwrap();
    let same_check = rename(
        &c,
        &check(&c, &old.0, "accepted"),
        &format!("held:{}", id("job 1")),
    );
    book.take_check(&same_check, now - 1).unwrap();
    assert_eq!(payments(&book), 1);

    for _ in 0..TRIAL {
        earn(&mut book, &a, now);
    }
    for _ in 0..TRIAL {
        earn(&mut book, &b, now);
    }
    recheck_all(&mut book, &r, |_| true, now);
    assert_eq!(
        book.together(|book| book.settle(now + HOLD_MS)).unwrap(),
        19
    );
    assert_eq!(payments(&book), 20);
    assert!(book.seals_hold().unwrap());
    assert_eq!(book.standing(&name(&a)).unwrap().held, 1);
}

#[test]
fn reference_computers_check_and_do_not_earn() {
    let (a, [r, s]) = (key(1), references());
    let mut book = open(3, 1.0);
    assert_eq!(next(&mut book, &r, NOW)["say"], "wait");
    earn(&mut book, &a, NOW);
    let task = next(&mut book, &r, NOW);
    assert_eq!(
        (&task["say"], &task["job"]["text"]),
        (&json!("recheck"), &json!("job 0"))
    );
    // Who wrote it is not told. The other reference computer does not do the same work.
    assert!(!task.to_string().contains(&name(&a)));
    assert_eq!(next(&mut book, &s, NOW)["say"], "wait");
    assert_eq!(next(&mut book, &r, NOW)["answer"], task["answer"]);
    // An answer that this computer could not finish is not the first it gets next time.
    earn(&mut book, &a, NOW);
    assert_ne!(next(&mut book, &r, NOW)["answer"], task["answer"]);
    // Unless the first one does not come back.
    let late = NOW + 11 * MINUTE;
    let two = [next(&mut book, &s, late), next(&mut book, &s, late)];
    assert!(two.iter().any(|one| one["answer"] == task["answer"]));
    let result =
        json!({ "what": "recheck", "answer": task["answer"]["id"], "found": found(false) });
    assert_eq!(say(&mut book, &a, result.clone(), NOW)["say"], "refused");
    let mut unreadable = result.clone();
    unreadable["found"] = json!({ "same": -1 });
    assert_eq!(say(&mut book, &r, unreadable, NOW)["say"], "refused");
    let mut more = result.clone();
    more["found"]["note"] = json!("x");
    assert_eq!(say(&mut book, &r, more, NOW)["say"], "refused");
    let mut more = result.clone();
    more["note"] = json!("x");
    assert_eq!(say(&mut book, &r, more, NOW)["say"], "refused");
    let mut endless = result.clone();
    endless["found"]["misses"] = json!(vec![(0, 99.0); 701]);
    assert_eq!(say(&mut book, &r, endless, NOW)["say"], "refused");
    let mut unknown = result.clone();
    unknown["answer"] = json!("sha256:none");
    assert_eq!(say(&mut book, &r, unknown, NOW)["say"], "refused");
    assert_eq!(say(&mut book, &r, result.clone(), NOW)["say"], "thanks");
    // The same computer may say it twice, but it counts once.
    assert_eq!(say(&mut book, &r, result.clone(), NOW)["say"], "thanks");
    assert_eq!(book.standing(&name(&a)).unwrap().held, 2);
    assert_eq!(say(&mut book, &s, result, NOW)["say"], "thanks");
    assert_eq!(book.standing(&name(&a)).unwrap().held, 0);
}

#[test]
fn work_nobody_handed_out_is_not_paid_once_the_desk_is_open() {
    let (a, c) = (key(1), key(3));
    let campaign = project(&a);
    let now = chrono::Utc::now().timestamp_millis();
    // Never open, opened between the result and its check, open all along.
    for (from, paid) in [(i64::MAX, 1), (now + 1, 1), (0, 0)] {
        let mut book = Book::in_memory(now - MINUTE).unwrap();
        book.desk = Some(Desk::new(from, references().iter().map(name).collect()).unwrap());
        let done = work(&a, &campaign, 0, Answer::default());
        book.take_result(&done.0, std::slice::from_ref(&done.1), now)
            .unwrap();
        book.take_check(&check(&c, &done.0, "accepted"), now + MINUTE)
            .unwrap();
        assert_eq!(payments(&book), paid);
        let unpaid = &book.count(now + MINUTE).unwrap()["unpaid"];
        assert_eq!(unpaid.as_array().unwrap().len(), 1 - paid);
        if paid == 0 {
            assert_eq!(unpaid[0]["reason"], "not a job the keeper handed out");
        }
    }
}

#[test]
fn new_names_cannot_take_every_job() {
    let (known, [r, _]) = (key(1), references());
    let mut book = open(400, 1.0);
    for _ in 0..TRIAL {
        earn(&mut book, &known, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    let crowd: Vec<Keypair> = (0..301).map(|_| Keypair::generate_ed25519()).collect();
    let got = crowd
        .iter()
        .filter(|who| next(&mut book, who, NOW)["say"] == "job")
        .count();
    assert_eq!(got, 300);
    // Whoever has shown real work still gets jobs, and so does the crowd half an hour later.
    assert_eq!(next(&mut book, &known, NOW)["say"], "job");
    assert_eq!(
        next(&mut book, &crowd[300], NOW + 31 * MINUTE)["say"],
        "job"
    );
}

#[test]
fn a_name_that_only_ever_failed_is_still_a_new_one() {
    let (bad, [r, s]) = (key(1), references());
    let mut book = open(700, 1.0);
    for _ in 0..2 * TRIAL {
        earn(&mut book, &bad, NOW);
        recheck_all(&mut book, &r, |_| false, NOW);
        recheck_all(&mut book, &s, |_| false, NOW);
    }
    // Every job it spoiled is open again, behind the ones nobody has seen.
    assert_eq!(book.count(NOW).unwrap()["desk"]["jobsLeft"], 700);
    assert_eq!(
        next(&mut book, &bad, NOW)["job"]["text"],
        format!("job {}", 2 * TRIAL)
    );
    let crowd: Vec<Keypair> = (0..300).map(|_| Keypair::generate_ed25519()).collect();
    let got = crowd
        .iter()
        .filter(|who| next(&mut book, who, NOW)["say"] == "job")
        .count();
    assert_eq!(got, 299);
}

#[test]
fn a_known_computer_that_fails_is_a_new_one_again() {
    let (a, [r, s]) = (key(1), references());
    let mut book = open(400, 0.0);
    for _ in 0..TRIAL {
        earn(&mut book, &a, NOW);
    }
    recheck_all(&mut book, &r, |_| true, NOW);
    earn(&mut book, &a, NOW);
    recheck_all(&mut book, &r, |_| false, NOW);
    recheck_all(&mut book, &s, |_| false, NOW);
    assert_eq!(next(&mut book, &a, NOW)["say"], "job");
    let crowd: Vec<Keypair> = (0..300).map(|_| Keypair::generate_ed25519()).collect();
    let got = crowd
        .iter()
        .filter(|who| next(&mut book, who, NOW)["say"] == "job")
        .count();
    assert_eq!(got, 299);
}

#[test]
fn a_spoiled_job_is_done_by_somebody_else() {
    let (bad, good, [r, s]) = (key(1), key(2), references());
    let mut book = open(1, 1.0);
    let job = earn(&mut book, &bad, NOW);
    recheck_all(&mut book, &r, |_| false, NOW);
    recheck_all(&mut book, &s, |_| false, NOW);
    assert_eq!(next(&mut book, &bad, NOW)["say"], "wait");
    assert_eq!(earn(&mut book, &good, NOW), job);
    assert_eq!(recheck_all(&mut book, &r, |_| true, NOW), 1);
    assert_eq!(
        book.standing(&name(&good)).unwrap(),
        Standing { held: 1, passed: 1 }
    );
}

#[test]
fn only_the_newest_failures_are_kept() {
    let (bad, [r, s]) = (key(1), references());
    let mut book = open(30, 1.0);
    book.desk.as_mut().unwrap().failed_kept = 20;
    let mut ids = vec![];
    for n in 0..23 {
        earn(&mut book, &bad, NOW + n);
        for reference in [&r, &s] {
            let task = next(&mut book, reference, NOW + n);
            let id = task["answer"]["id"].as_str().unwrap().to_string();
            say(
                &mut book,
                reference,
                json!({ "what": "recheck", "answer": id, "found": found(false) }),
                NOW + n,
            );
            ids.push(id);
        }
    }
    let kept = |id: &String| book.evidence(id).unwrap().is_some();
    // Two reference computers looked at each, so every id is there twice.
    assert!(ids[..6].iter().all(|id| !kept(id)) && ids[6..].iter().all(kept));
}

#[test]
fn broken_job_files_are_refused() {
    let mut book = open(0, 1.0);
    let long = json!({ "source": {}, "text": "x".repeat(16 * 1024 + 1) }).to_string();
    for line in [
        "{",
        "{}",
        r#"{"source":{},"text":""}"#,
        r#"{"text":"x"}"#,
        &long,
    ] {
        assert!(
            book.together(|book| book.add_jobs([line].into_iter()))
                .is_err(),
            "{line:.40}"
        );
    }
    assert_eq!(book.count(NOW).unwrap()["desk"]["jobsLeft"], 0);
}

/// An old answer, which anybody can read, passes for new code that is almost the same.
#[test]
fn code_is_asked_about_only_once() {
    let mut book = open(0, 1.0);
    let line = |n: usize| format!("    balances[account{n}] = balances[account{n}] + {n};\n");
    let mut add = |place: &str, question: usize, code: String| {
        let job = json!({ "source": { "question": question },
            "text": format!("File: {place}\n```\n{code}```\nQuestion {question}") });
        book.add_jobs([job.to_string().as_str()].into_iter())
            .unwrap()
    };
    let code = |lines: std::ops::Range<usize>| lines.map(line).collect::<String>();
    assert_eq!(add("a", 0, code(0..40)), 1);
    assert_eq!(add("a", 1, code(0..40)), 1);
    // In another place, with other spaces, with other lines around or between, or in part.
    assert_eq!(add("b", 0, code(0..40)), 0);
    assert_eq!(add("a", 0, code(0..40).replace(' ', "")), 0);
    assert_eq!(add("a", 0, code(0..40) + &code(100..140)), 0);
    assert_eq!(add("a", 0, code(30..40)), 0);
    assert_eq!(add("a", 2, code(1..41)), 0);
    // What was refused is not remembered, and a few common lines are no reason.
    assert_eq!(add("a", 0, code(100..140) + &code(0..39)), 1);
    assert_eq!(
        add("a", 0, code(200..203) + "}\n);\nelse {\nreturn;\n[\n"),
        1
    );
    assert_eq!(
        add("a", 0, code(300..303) + "}\n);\nelse {\nreturn;\n[\n"),
        1
    );
    // The same code can still be asked another question from another place.
    assert_eq!(add("b", 1, code(0..40)), 0);
    assert_eq!(add("b", 2, code(0..40)), 1);
}
