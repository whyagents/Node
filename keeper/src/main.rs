use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use why_keeper::{book::Book, network};

fn setting(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

fn address(name: &str) -> Result<Option<libp2p::Multiaddr>, String> {
    setting(name)
        .map(|value| value.parse().map_err(|e| format!("{name}: {e}")))
        .transpose()
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let folder = PathBuf::from(setting("KEEPER_DATA_DIR").ok_or("set KEEPER_DATA_DIR")?);
    // Opened once, with its seals checked and its switch set, for whatever comes next.
    let book = Book::for_keeper(
        &folder.join("official.sqlite3"),
        network::now_ms(),
        std::env::var_os("KEEPER_WALLETS").as_deref(),
    )?;
    if std::env::args().nth(1).as_deref() == Some("count") {
        println!("{:#}", book.count(network::now_ms())?);
        return Ok(());
    }
    eprintln!(
        "wallet addresses: {}",
        match (book.takes_wallets(), book.shows_wallets()) {
            (true, _) => "taken",
            (false, true) => "on record, no new ones taken",
            (false, false) => "not taken",
        }
    );
    // Unless told otherwise the keeper talks to nobody but this machine.
    let settings = network::Settings {
        listen: address("KEEPER_LISTEN")?
            .unwrap_or_else(|| "/ip4/127.0.0.1/tcp/4001".parse().expect("fixed address")),
        public: address("KEEPER_PUBLIC_ADDR")?,
        relay: address("KEEPER_RELAY_ADDR")?,
    };
    let key = network::identity(&folder)?;
    let swarm = network::build(key.clone(), &settings)?;
    let web = setting("KEEPER_WEB").unwrap_or_else(|| "127.0.0.1:8080".to_string());
    let web = tokio::net::TcpListener::bind(&web)
        .await
        .map_err(|e| format!("{web}: {e}"))?;
    // With port 0 the machine chooses, so say what it chose.
    eprintln!(
        "the count is at http://{}",
        web.local_addr().map_err(|e| e.to_string())?
    );
    let book = Arc::new(Mutex::new(book));
    tokio::spawn(network::publish(web, book.clone(), key));
    #[cfg(unix)]
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    tokio::select! {
        done = network::run(swarm, book, settings) => done,
        _ = tokio::signal::ctrl_c() => Ok(()),
        _ = stop.recv() => Ok(()),
    }
}
