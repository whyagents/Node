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
use why_keeper::{book::Book, network::*, wire};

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
    for message in [
        inventory(&[], &[&v]),
        bundle(&[&w], &[&v]),
        naming(link(&a, WALLET)),
    ] {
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
    assert_eq!(answers[2]["payload"]["walletOnRecord"], WALLET);
    let (_, wallets) = read("/wallets?after=0").await;
    assert_eq!(wallets[0]["address"], WALLET);
    for path in [
        "/payments?after=x",
        "/wallets?after=x",
        "/evidence?result=none",
        "/other",
    ] {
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
        // It reads the wallet table too: same seals, same signatures.
        let script = format!(
            "import {{ get, readWallets }} from {:?}; const url = 'http://{web_address}/'; console.log((await readWallets(url, await get(url, '/'))).rows[0].address)",
            concat!("file://", env!("CARGO_MANIFEST_DIR"), "/record.mjs")
        );
        let node_bin = node.clone();
        let read = tokio::task::spawn_blocking(move || {
            std::process::Command::new(node_bin)
                .args(["--input-type=module", "-e", &script])
                .output()
                .unwrap()
        });
        let read = read.await.unwrap();
        assert_eq!(
            String::from_utf8_lossy(&read.stdout).trim(),
            WALLET,
            "{}",
            String::from_utf8_lossy(&read.stderr)
        );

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
