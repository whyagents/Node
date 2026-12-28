//! A real connection, on this machine's loopback address only.
mod common;
use common::*;
use futures::StreamExt;
use libp2p::{
    noise, request_response, swarm::SwarmEvent, tcp, yamux, StreamProtocol, SwarmBuilder,
};
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use why_keeper::{
    atp::{agent_id, sign_canonical},
    book::Book,
    desk::{Desk, HOLD_MS, MODEL_DIGEST},
    network::*,
    wire,
};

#[tokio::test]
async fn a_computer_offers_work_over_the_wire_and_the_count_is_published() {
    let settings = Settings {
        listen: "/ip4/127.0.0.1/tcp/0".parse().unwrap(),
        public: None,
        relay: None,
    };
    let mut keeper = build(key(9), &settings).unwrap();
    let address = loop {
        if let SwarmEvent::NewListenAddr { address, .. } = keeper.select_next_some().await {
            break address;
        }
    };
    let keeper_id = *keeper.local_peer_id();
    let book = Arc::new(Mutex::new(Book::in_memory(now_ms() - 60_000).unwrap()));
    tokio::spawn(run(keeper, book.clone(), settings));
    let web = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let web_address = web.local_addr().unwrap();
    tokio::spawn(publish(web, book.clone(), key(9)));

    let mut home = SwarmBuilder::with_existing_identity(key(1))
        .with_tokio()
        .with_tcp(
            tcp::Config::default(),
            noise::Config::new,
            yamux::Config::default,
        )
        .unwrap()
        .with_behaviour(|_| {
            request_response::json::Behaviour::<Value, Value>::new(
                [(
                    StreamProtocol::new(wire::PROTOCOL),
                    request_response::ProtocolSupport::Full,
                )],
                request_response::Config::default(),
            )
        })
        .unwrap()
        .build();
    home.add_peer_address(keeper_id, address);
    let (a, c) = (key(1), key(3));
    let w = work(&a, &project(&a), 0, Answer::default());
    let v = check(&c, &w.0, "accepted");
    let mut answers = vec![];
    for message in [inventory(&[], &[&v]), bundle(&[&w], &[&v])] {
        home.behaviour_mut().send_request(&keeper_id, message);
        let answer = tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                match home.select_next_some().await {
                    SwarmEvent::Behaviour(request_response::Event::Message {
                        message: request_response::Message::Response { response, .. },
                        ..
                    }) => break response,
                    SwarmEvent::Behaviour(request_response::Event::OutboundFailure {
                        error,
                        ..
                    }) => panic!("{error}"),
                    _ => {}
                }
            }
        })
        .await
        .unwrap();
        answers.push(answer);
    }
    assert_eq!(
        answers[0]["payload"]["missingVerifications"][0],
        v.verification_id.as_str()
    );
    assert_eq!(answers[1]["payload"]["verifications"], 1);

    let read = |path: &'static str| async move {
        let mut page = tokio::net::TcpStream::connect(web_address).await.unwrap();
        page.write_all(format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut text = String::new();
        page.read_to_string(&mut text).await.unwrap();
        let body = text.split("\r\n\r\n").nth(1).unwrap().to_string();
        (
            text.starts_with("HTTP/1.1 200"),
            serde_json::from_str::<Value>(&body).unwrap(),
        )
    };
    let (ok, mut count) = read("/").await;
    assert!(ok);
    assert_eq!(count["totalCredits"], 140);
    // Signed by the keeper, over everything it says.
    let signature = count.as_object_mut().unwrap().remove("signature").unwrap();
    let valid = |count: &Value| {
        why_keeper::atp::verify_canonical(&key(9).public(), count, signature.as_str().unwrap())
            .is_ok()
    };
    assert!(valid(&count));
    count["totalCredits"] = 141.into();
    assert!(!valid(&count));

    let (_, payments) = read("/payments?after=0").await;
    assert_eq!(payments[0]["seal"], count["lastSeal"]);
    assert_eq!(read("/payments?after=1").await.1, serde_json::json!([]));
    for path in ["/payments?after=x", "/evidence?result=none", "/other"] {
        assert!(!read(path).await.0, "{path}");
    }

    // The public checking script agrees, and notices a payment that was changed.
    if let Ok(node) = std::env::var("NODE_BIN") {
        let history = std::env::temp_dir().join("keeper-history.ndjson");
        let _ = std::fs::remove_file(&history);
        let run = |keeper: String| {
            let (node, history) = (node.clone(), history.clone());
            tokio::task::spawn_blocking(move || {
                std::process::Command::new(node)
                    .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/check-count.mjs"))
                    .arg(history)
                    .env("COUNT_URL", format!("http://{web_address}/"))
                    .env("COUNT_KEEPER", keeper)
                    .output()
                    .unwrap()
            })
        };
        let id = why_keeper::atp::agent_id(&key(9).public());
        let good = run(id.clone()).await.unwrap();
        assert!(
            good.status.success(),
            "{}",
            String::from_utf8_lossy(&good.stderr)
        );
        assert!(run(id.clone()).await.unwrap().status.success());
        let noted = std::fs::read_to_string(&history).unwrap();
        assert_eq!(noted.lines().count(), 1);
        let other = why_keeper::atp::agent_id(&key(8).public());
        assert!(!run(other).await.unwrap().status.success());
        let seal = payments[0]["seal"].as_str().unwrap();
        std::fs::write(&history, noted.replace(seal, "sha256:0")).unwrap();
        let changed = run(id).await.unwrap();
        assert!(String::from_utf8_lossy(&changed.stderr).contains("history changed"));
    }
}

/// Send one request in two parts, as a slow line would, and read the whole answer.
async fn ask(address: std::net::SocketAddr, head: &str, body: &[u8]) -> Option<(String, Value)> {
    let mut line = tokio::net::TcpStream::connect(address).await.unwrap();
    line.write_all(head.as_bytes()).await.unwrap();
    line.flush().await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    let _ = line.write_all(body).await;
    let mut text = String::new();
    line.read_to_string(&mut text).await.ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    Some((
        head[9..12].to_string(),
        serde_json::from_str(body).unwrap_or_default(),
    ))
}

#[tokio::test]
async fn a_job_is_handed_out_answered_and_checked_over_a_real_connection() {
    let id = |n: u8| agent_id(&key(n).public());
    let mut book = Book::in_memory(now_ms() - 60_000).unwrap();
    book.desk = Some(Desk::new(now_ms() - 1_000, vec![id(101), id(102)]).unwrap());
    let jobs: Vec<String> = (0..10)
        .map(|n| {
            serde_json::json!({ "source": { "path": n }, "text": format!("job {n}") }).to_string()
        })
        .collect();
    book.add_jobs(jobs.iter().map(String::as_str)).unwrap();
    let book = Arc::new(Mutex::new(book));
    let web = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = web.local_addr().unwrap();
    tokio::spawn(publish(web, book.clone(), key(9)));

    let post = |who: u8, mut message: Value| async move {
        message["network"] = wire::NETWORK_ID.into();
        message["computer"] = agent_id(&key(who).public()).into();
        message["signature"] = sign_canonical(&key(who), &message).unwrap().into();
        let body = message.to_string();
        let head = format!(
            "POST /desk HTTP/1.1\r\nhost: x\r\nContent-Length: {}\r\n\r\n",
            body.len()
        );
        let (status, answer) = ask(address, &head, body.as_bytes()).await.unwrap();
        assert_eq!(status, "200");
        answer
    };
    for _ in 0..10 {
        let job = post(
            1,
            serde_json::json!({ "what": "next", "model": MODEL_DIGEST }),
        )
        .await;
        let done = post(
            1,
            serde_json::json!({
            "what": "answer", "job": job["job"]["id"], "text": "“fine”", "pieces": [3, 4, 3], "ended": "stop" }),
        );
        assert_eq!(done.await["say"], "thanks");
        let task = post(
            101,
            serde_json::json!({ "what": "next", "model": MODEL_DIGEST }),
        )
        .await;
        assert_eq!(task["answer"]["text"], "“fine”");
        let found = serde_json::json!({ "same": 200, "misses": [[4, 0.123456789]], "end": 0.0 });
        let done = post(
            101,
            serde_json::json!({ "what": "recheck", "answer": task["answer"]["id"], "found": found }),
        );
        assert_eq!(done.await["say"], "thanks");
    }

    // Senders that never finish take no place from anybody who wants the count, and make
    // room for other messages after three seconds.
    let mut slow = vec![];
    for _ in 0..260 {
        let mut line = tokio::net::TcpStream::connect(address).await.unwrap();
        line.write_all(b"POST /desk HTTP/1.1\r\ncontent-length: 9\r\n\r\n")
            .await
            .unwrap();
        slow.push(line);
    }
    assert_eq!(
        ask(address, "GET / HTTP/1.1\r\n\r\n", b"").await.unwrap().0,
        "200"
    );
    let head = |length: usize| format!("POST /desk HTTP/1.1\r\ncontent-length: {length}\r\n\r\n");
    assert_eq!(ask(address, &head(3), b"{x}").await.unwrap().0, "503");
    tokio::time::sleep(Duration::from_millis(3_200)).await;
    assert_eq!(ask(address, &head(3), b"{x}").await.unwrap().0, "404");
    drop(slow);
    tokio::time::sleep(Duration::from_millis(50)).await;

    // What is not a message is answered with 404, and a head without end with nothing.
    // The line may close before the answer to an endless one is read.
    let endless = ask(address, &head(200 * 1024), b"{}").await;
    assert!(endless.is_none_or(|(status, _)| status == "404"));
    assert!(ask(address, &"x".repeat(20 * 1024), b"").await.is_none());

    // The public checking script counts payments that name no checker.
    assert_eq!(book.lock().unwrap().settle(now_ms() + HOLD_MS).unwrap(), 10);
    let count = ask(address, "GET / HTTP/1.1\r\n\r\n", b"").await.unwrap().1;
    assert_eq!(
        (
            &count["totalCredits"],
            count["computers"].as_array().unwrap().len()
        ),
        (&1000.into(), 1)
    );
    // Some programs write the colon in an id in another way.
    let paid = ask(address, "GET /payments HTTP/1.1\r\n\r\n", b"")
        .await
        .unwrap()
        .1;
    let id = paid[0]["result"].as_str().unwrap().replace(':', "%3A");
    let evidence = ask(
        address,
        &format!("GET /evidence?result={id} HTTP/1.1\r\n\r\n"),
        b"",
    )
    .await
    .unwrap()
    .1;
    assert_eq!(evidence["answer"]["text"], "“fine”");
    if let Ok(node) = std::env::var("NODE_BIN") {
        let checked = tokio::task::spawn_blocking(move || {
            std::process::Command::new(node)
                .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/check-count.mjs"))
                .env("COUNT_URL", format!("http://{address}/"))
                .env("COUNT_KEEPER", agent_id(&key(9).public()))
                .output()
                .unwrap()
        });
        let checked = checked.await.unwrap();
        assert!(
            checked.status.success(),
            "{}",
            String::from_utf8_lossy(&checked.stderr)
        );
    }
}
