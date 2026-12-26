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
    tokio::spawn(publish(web, book.clone()));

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

    let mut page = tokio::net::TcpStream::connect(web_address).await.unwrap();
    page.write_all(b"GET / HTTP/1.1\r\n\r\n").await.unwrap();
    let mut text = String::new();
    page.read_to_string(&mut text).await.unwrap();
    let count: Value = serde_json::from_str(text.split("\r\n\r\n").nth(1).unwrap()).unwrap();
    assert_eq!(count["totalCredits"], 140);
}
