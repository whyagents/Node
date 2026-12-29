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

    // As it runs today, never told about wallets: no page of them is there, just as
    // any other page that does not exist, and the count does not mention them.
    let status = |path: &'static str| async move {
        let mut page = tokio::net::TcpStream::connect(web_address).await.unwrap();
        page.write_all(format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut text = String::new();
        page.read_to_string(&mut text).await.unwrap();
        text
    };
    for path in [
        "/wallets",
        "/wallets?after=0",
        "/wallets?after=",
        "/wallets/",
        "/other",
    ] {
        let answer = status(path).await;
        assert!(
            answer.starts_with("HTTP/1.1 404 Not Found"),
            "{path}: {answer}"
        );
        assert!(answer.ends_with("{}\n"), "{path}: {answer}");
    }
    let count = status("/").await;
    assert!(count.starts_with("HTTP/1.1 200 OK") && !count.to_lowercase().contains("wallet"));
    book.lock().unwrap().take_wallets(true).unwrap();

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
    // Switched off again, what is on record stays public.
    book.lock().unwrap().take_wallets(false).unwrap();
    assert_eq!(read("/wallets?after=0").await.1, wallets);
    assert_eq!(read("/").await.1["walletsNamed"], 1);
    assert!(status("/wallets")
        .await
        .starts_with("HTTP/1.1 404 Not Found"));
    book.lock().unwrap().take_wallets(true).unwrap();

    // The public checking script agrees, and notices a payment that was changed.
    if let Ok(node) = std::env::var("NODE_BIN") {
        // A name of its own, so that two runs at the same time do not write into one file.
        let history =
            std::env::temp_dir().join(format!("keeper-history-{}.ndjson", std::process::id()));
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
        let _ = std::fs::remove_file(&history);
    }
}

/// The keeper program itself, on this machine's loopback address only, with no relay,
/// nothing from this test's environment, and a key of its own in `folder`.
struct Started {
    program: std::process::Child,
    said: Arc<Mutex<Vec<String>>>,
}
impl Drop for Started {
    fn drop(&mut self) {
        let _ = self.program.kill();
        let _ = self.program.wait();
    }
}
impl Started {
    fn said(&self) -> String {
        self.said.lock().unwrap().join("\n")
    }
    /// The rest of the line it wrote that begins with `start`.
    fn line(&self, start: &str) -> Option<String> {
        let said = self.said.lock().unwrap();
        said.iter()
            .find_map(|line| line.strip_prefix(start).map(str::to_string))
    }
    /// A page of its count, with the status line.
    fn page(&self, path: &str) -> String {
        use std::io::{Read, Write};
        let at = self.line("the count is at http://").unwrap();
        assert!(at.starts_with("127.0.0.1:"), "{at}");
        let mut page = std::net::TcpStream::connect(at).unwrap();
        page.write_all(format!("GET {path} HTTP/1.1\r\n\r\n").as_bytes())
            .unwrap();
        let mut text = String::new();
        page.read_to_string(&mut text).unwrap();
        text
    }
    /// Where a computer reaches it.
    fn address(&self) -> (libp2p::PeerId, libp2p::Multiaddr) {
        let address: libp2p::Multiaddr = self.line("listening on ").unwrap().parse().unwrap();
        assert!(
            address.to_string().starts_with("/ip4/127.0.0.1/"),
            "{address}"
        );
        let Some(libp2p::multiaddr::Protocol::P2p(id)) = address.iter().last() else {
            panic!("{address} does not end in the keeper's name");
        };
        (id, address)
    }
}

/// Starts the keeper and waits until it listens. If it ends instead, what it said.
async fn start_keeper(folder: &std::path::Path, wallets: Option<&str>) -> Result<Started, String> {
    use std::io::BufRead;
    let mut program = std::process::Command::new(env!("CARGO_BIN_EXE_why-keeper"));
    program
        .env_clear()
        .env("KEEPER_DATA_DIR", folder)
        .env("KEEPER_LISTEN", "/ip4/127.0.0.1/tcp/0")
        .env("KEEPER_WEB", "127.0.0.1:0")
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::piped());
    if let Some(wallets) = wallets {
        program.env("KEEPER_WALLETS", wallets);
    }
    let mut program = program.spawn().unwrap();
    let said = Arc::new(Mutex::new(Vec::new()));
    let (lines, log) = (program.stderr.take().unwrap(), said.clone());
    let reading = std::thread::spawn(move || {
        for line in std::io::BufReader::new(lines).lines().map_while(Result::ok) {
            log.lock().unwrap().push(line);
        }
    });
    let mut keeper = Started { program, said };
    // A minute, for a slow or busy machine. A keeper that ends is noticed at once.
    for _ in 0..1200 {
        if keeper.line("listening on ").is_some() {
            return Ok(keeper);
        }
        if let Some(ended) = keeper.program.try_wait().unwrap() {
            let _ = reading.join();
            return Err(format!("{ended}: {}", keeper.said()));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(format!("it neither listened nor ended: {}", keeper.said()))
}

/// What the started keeper answers to a computer's messages, one after the other.
async fn answers_of(keeper: &Started, messages: Vec<Value>) -> Vec<Value> {
    let (keeper_id, address) = keeper.address();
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
    let mut answers = vec![];
    for message in messages {
        home.behaviour_mut().send_request(&keeper_id, message);
        let answer = tokio::time::timeout(Duration::from_secs(30), async {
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
    answers
}

/// The keeper as it is really started. Without a word about wallets it serves and
/// answers as before them. With `on` it takes one. After that it does not start
/// without a word, and with `off` it takes no new one and keeps the record public.
#[tokio::test]
async fn the_started_keeper_takes_a_wallet_only_when_told_to() {
    // Removed when the test ends, also when it fails.
    struct Folder(std::path::PathBuf);
    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    let dir = std::env::temp_dir().join(format!("keeper-started-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let _removed = Folder(dir.clone());
    let (a, b, c) = (key(1), key(2), key(3));
    // The work is done after the keeper's first start: older work is not counted.
    let job = |worker: &libp2p::identity::Keypair, unit: usize| {
        let w = work(worker, &project(&a), unit, Answer::default());
        let v = check(&c, &w.0, "accepted");
        bundle(&[&w], &[&v])
    };

    // Never told, as it runs today.
    let never = dir.join("never");
    {
        let keeper = start_keeper(&never, None).await.unwrap();
        assert!(
            keeper.said().contains("wallet addresses: not taken"),
            "{}",
            keeper.said()
        );
        let answers = answers_of(&keeper, vec![job(&a, 0), naming(link(&a, WALLET))]).await;
        assert_eq!(answers[0]["payload"]["verifications"], 1);
        assert_eq!(answers[1]["payload"]["accepted"], true);
        assert!(!answers[1].to_string().to_lowercase().contains("wallet"));
        let count = keeper.page("/");
        assert!(
            count.starts_with("HTTP/1.1 200 OK") && count.contains("\"jobsPaid\": 1"),
            "{count}"
        );
        assert!(!count.to_lowercase().contains("wallet"), "{count}");
        let page = keeper.page("/wallets?after=0");
        assert!(page.starts_with("HTTP/1.1 404 Not Found"), "{page}");
    }

    // Told to take them.
    let told = dir.join("told");
    {
        let keeper = start_keeper(&told, Some("on")).await.unwrap();
        assert!(
            keeper.said().contains("wallet addresses: taken"),
            "{}",
            keeper.said()
        );
        let answers = answers_of(&keeper, vec![job(&a, 0), naming(link(&a, WALLET))]).await;
        assert_eq!(answers[0]["payload"]["verifications"], 1);
        assert_eq!(answers[1]["payload"]["walletOnRecord"], WALLET);
        let count = keeper.page("/");
        assert!(
            count.contains("\"jobsPaid\": 1") && count.contains("\"walletsNamed\": 1"),
            "{count}"
        );
        let page = keeper.page("/wallets?after=0");
        assert!(
            page.starts_with("HTTP/1.1 200 OK") && page.contains(WALLET),
            "{page}"
        );
    }

    // The same book, started without a word: it does not start, and says why.
    for forgotten in [None, Some("")] {
        let ended = start_keeper(&told, forgotten)
            .await
            .err()
            .expect("a start that forgot the setting is refused");
        assert!(ended.contains("KEEPER_WALLETS"), "{forgotten:?}: {ended}");
    }

    // With off it starts, takes no new address, and keeps the record public.
    {
        let keeper = start_keeper(&told, Some("off")).await.unwrap();
        let said = keeper.said();
        assert!(
            said.contains("wallet addresses: on record, no new ones taken"),
            "{said}"
        );
        let answers = answers_of(
            &keeper,
            vec![
                job(&b, 1),
                naming(link(&b, OTHER_WALLET)),
                naming(link(&a, WALLET)),
            ],
        )
        .await;
        assert_eq!(answers[0]["payload"]["verifications"], 1);
        for answer in &answers[1..] {
            assert_eq!(answer["payload"]["accepted"], true);
            assert!(
                !answer.to_string().to_lowercase().contains("wallet"),
                "{answer}"
            );
        }
        let count = keeper.page("/");
        assert!(
            count.contains("\"jobsPaid\": 2") && count.contains("\"walletsNamed\": 1"),
            "{count}"
        );
        let page = keeper.page("/wallets?after=0");
        assert!(
            page.starts_with("HTTP/1.1 200 OK") && page.contains(WALLET),
            "{page}"
        );
        assert!(!page.contains(OTHER_WALLET), "{page}");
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
