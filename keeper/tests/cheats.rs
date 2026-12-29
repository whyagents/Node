//! Does cheating pay? Whole computers play against the real desk for weeks.
//!
//! `cargo test --release --test cheats -- --ignored --nocapture` prints the long table.
mod common;
use common::key;
use libp2p::identity::Keypair;
use serde_json::{json, Value};
use why_keeper::{
    atp::{agent_id, sign_canonical},
    book::Book,
    desk::{self, Desk, HOLD_MS, JOB_CREDITS, MODEL_DIGEST},
    wire::NETWORK_ID,
};

const NOW: i64 = 1_800_000_000_000;
const DAY: i64 = 24 * 60 * 60 * 1000;

/// The same draws every time, so that a test never fails by chance.
fn dice(seed: u64) -> impl FnMut() -> f64 + Send {
    // Spread out, because the first draws from a small number are small as well.
    let mut state = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as f64 / (1u64 << 53) as f64
    }
}

fn say(book: &mut Book, who: &Keypair, mut message: Value, now: i64) -> Value {
    message["network"] = json!(NETWORK_ID);
    message["computer"] = json!(agent_id(&who.public()));
    message["signature"] = json!(sign_canonical(who, &message).unwrap());
    desk::answer(book, &message, now).unwrap()
}

#[derive(Debug)]
struct Outcome {
    /// Of a hundred jobs, how many were paid.
    paid: f64,
    /// Of a hundred jobs, how many were done without the agreed model.
    faked: f64,
    rechecks: f64,
}

/// `fakes(n, dice)` says whether the n-th answer is made without the agreed model.
/// Every fake that is checked again is recognised, `caught` of the time. The reference
/// computers come when `check_after(n)` says so, or when the computer gets no more work
/// without them.
fn play(
    seed: u64,
    jobs: usize,
    per_day: i64,
    check_after: impl Fn(usize) -> bool,
    caught: f64,
    fakes: impl Fn(usize, f64) -> bool,
) -> Outcome {
    let (worker, references) = (key(1), [key(101), key(102)]);
    let mut book = Book::in_memory(NOW - DAY).unwrap();
    let mut desk = Desk::new(
        NOW,
        references.iter().map(|k| agent_id(&k.public())).collect(),
    )
    .unwrap();
    desk.draw = Box::new(dice(seed * 7_919));
    book.desk = Some(desk);
    let lines: Vec<String> = (0..jobs)
        .map(|n| json!({ "source": {}, "text": format!("job {n}") }).to_string())
        .collect();
    book.together(|book| book.add_jobs(lines.iter().map(String::as_str)))
        .unwrap();
    let (mut chance, mut faked, mut rechecks, mut paid) = (dice(seed * 104_729), 0, 0, 0);
    let mut now = NOW;
    let check = |book: &mut Book, now: i64, chance: &mut dyn FnMut() -> f64| {
        let mut done = 0;
        loop {
            let before = done;
            for reference in &references {
                let task = say(
                    book,
                    reference,
                    json!({ "what": "next", "model": MODEL_DIGEST }),
                    now,
                );
                if task["say"] == "recheck" {
                    let bad = task["answer"]["text"] == "fake" && chance() < caught;
                    let misses: Vec<(u32, f64)> = if bad {
                        (0..60).map(|n| (n, 99.0)).collect()
                    } else {
                        vec![]
                    };
                    let found = json!({ "same": 200, "misses": misses, "end": 0.0 });
                    say(
                        book,
                        reference,
                        json!({ "what": "recheck", "answer": task["answer"]["id"], "found": found }),
                        now,
                    );
                    done += 1;
                }
            }
            if done == before {
                return done;
            }
        }
    };
    for n in 0..jobs {
        now += DAY / per_day;
        let next = json!({ "what": "next", "model": MODEL_DIGEST });
        let mut job = say(&mut book, &worker, next.clone(), now);
        if job["say"] == "wait" {
            rechecks += check(&mut book, now, &mut chance);
            job = say(&mut book, &worker, next, now);
        }
        let fake = fakes(n, chance());
        faked += usize::from(fake);
        let text = if fake { "fake" } else { "real" };
        let answer = json!({ "what": "answer", "job": job["job"]["id"], "text": text, "pieces": [4], "ended": "stop" });
        assert_eq!(say(&mut book, &worker, answer, now)["say"], "thanks");
        if check_after(n) {
            rechecks += check(&mut book, now, &mut chance);
        }
        if n % 20 == 0 {
            paid += book.settle(now).unwrap();
        }
    }
    rechecks += check(&mut book, now, &mut chance);
    // The keeper settles every minute, and pays a computer 500 answers at a time.
    loop {
        match book.settle(now + HOLD_MS).unwrap() {
            0 => break,
            some => paid += some,
        }
    }
    assert_eq!(
        book.count(now).unwrap()["totalCredits"],
        paid as i64 * i64::from(JOB_CREDITS)
    );
    let share = |part: usize| 100.0 * part as f64 / jobs as f64;
    Outcome {
        paid: share(paid),
        faked: share(faked),
        rechecks: share(rechecks),
    }
}

/// The average of many computers that all do the same.
fn average(times: u64, one: impl Fn(u64) -> Outcome + Sync) -> Outcome {
    let all: Vec<Outcome> = std::thread::scope(|scope| {
        let one = &one;
        let threads: Vec<_> = (0..8)
            .map(|t| {
                scope.spawn(move || {
                    (1..=times)
                        .filter(|n| n % 8 == t)
                        .map(one)
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|thread| thread.join().unwrap())
            .collect()
    });
    let mean = |part: fn(&Outcome) -> f64| all.iter().map(part).sum::<f64>() / all.len() as f64;
    Outcome {
        paid: mean(|o| o.paid),
        faked: mean(|o| o.faked),
        rechecks: mean(|o| o.rechecks),
    }
}

/// A fake saves at most what a job brings: nobody works at a loss. So cheating does
/// not pay when more pay is lost than answers were faked.
fn pays_off(outcome: &Outcome) -> bool {
    100.0 - outcome.paid < outcome.faked
}

#[test]
fn honest_work_is_paid_in_full_and_cheating_does_not_pay() {
    for every in [1, 100] {
        assert_eq!(
            play(1, 200, 100, |n| n % every == 0, 1.0, |_, _| false).paid,
            100.0
        );
        for share in [0.1, 1.0] {
            let cheat = average(12, |seed| {
                play(
                    seed,
                    200,
                    100,
                    |n| n % every == 0,
                    1.0,
                    |_, chance| chance < share,
                )
            });
            assert!(!pays_off(&cheat), "{every} {share}: {cheat:?}");
        }
    }
}

/// Real work first, then as many fakes as possible before anybody looks, then real work
/// again to pass the new trial.
#[test]
fn a_burst_of_fakes_brings_nothing() {
    for real in [10, 20, 40] {
        for burst in [5, 15, 25] {
            let jobs = real + burst + 10;
            let cheat = average(96, |seed| {
                play(
                    seed,
                    jobs,
                    100_000,
                    |n| n == real - 1 || n == real + burst - 1,
                    1.0,
                    |n, _| (real..real + burst).contains(&n),
                )
            });
            let gained = (cheat.paid + cheat.faked - 100.0) * jobs as f64 / 100.0;
            println!("{real} real, {burst} faked: {gained:.1} jobs gained");
            assert!(gained < 0.0, "{real} {burst}: {gained} {cheat:?}");
        }
    }
}

/// `TABLE=20,1,1.0` prints one part: jobs a day, how often the reference computers come, caught.
#[test]
#[ignore = "prints a table and takes a minute for each part"]
fn the_long_table() {
    let part = std::env::var("TABLE").unwrap_or("20,1,1.0".into());
    let part: Vec<f64> = part.split(',').map(|n| n.parse().unwrap()).collect();
    let (per_day, every, caught) = (part[0] as i64, part[1] as usize, part[2]);
    let jobs = (per_day * 10).clamp(300, 3_000) as usize;
    let times = (24_000 / jobs as u64).clamp(8, 80);
    let line = |what: String, o: Outcome| {
        let verdict = if o.faked == 0.0 {
            ""
        } else if pays_off(&o) {
            "YES"
        } else {
            "no"
        };
        println!("{per_day:>6} {every:>5} {caught:>4} {what:>12} faked {:>5.1} paid {:>5.1} rechecks {:>5.1} {verdict}", o.faked, o.paid, o.rechecks);
    };
    for share in [0.0, 0.01, 0.03, 0.1, 0.3, 1.0] {
        line(
            format!("some {share}"),
            average(times, |seed| {
                play(
                    seed,
                    jobs,
                    per_day,
                    |n| n % every == 0,
                    caught,
                    |_, chance| chance < share,
                )
            }),
        );
    }
    for last in [0.02, 0.1, 0.3, 0.9] {
        let from = (jobs as f64 * (1.0 - last)) as usize;
        line(
            format!("last {last}"),
            average(times, |seed| {
                play(
                    seed,
                    jobs,
                    per_day,
                    |n| n % every == 0,
                    caught,
                    |n, _| n >= from,
                )
            }),
        );
    }
}
