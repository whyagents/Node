use std::{
    io::BufRead,
    path::PathBuf,
    sync::{Arc, Mutex},
};

use why_keeper::{
    book::{millis, Book},
    desk::Desk,
    network,
};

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

/// The job desk opens on the day in `KEEPER_WORK_FROM`, and stays closed without one.
/// With a mistake in either setting the keeper does not start: better no count for a
/// minute than one that pays by the old rules after that day.
/// `KEEPER_REFERENCES` names the computers that check answers, separated by commas.
fn desk() -> Result<Option<Desk>, String> {
    let Some(from) = setting("KEEPER_WORK_FROM") else {
        return Ok(None);
    };
    let from = millis(&from).ok_or("KEEPER_WORK_FROM is not a date like 2027-02-01T00:00:00Z")?;
    let references = setting("KEEPER_REFERENCES")
        .unwrap_or_default()
        .split(',')
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .collect();
    Desk::new(from, references).map(Some)
}

#[tokio::main]
async fn main() -> Result<(), String> {
    let folder = PathBuf::from(setting("KEEPER_DATA_DIR").ok_or("set KEEPER_DATA_DIR")?);
    // Opened once, with its seals checked and its switch set, for whatever comes next.
    let mut book = Book::for_keeper(
        &folder.join("official.sqlite3"),
        network::now_ms(),
        std::env::var_os("KEEPER_WALLETS").as_deref(),
    )?;
    if std::env::args().nth(1).as_deref() == Some("add-jobs") {
        let file = std::env::args().nth(2).ok_or("say which file")?;
        let jobs = std::fs::File::open(&file).map_err(|e| format!("{file}: {e}"))?;
        let mut lines = std::io::BufReader::new(jobs).lines();
        let (mut read, mut added) = (0, 0);
        loop {
            // A few at a time: the running keeper never waits long, and the machine is small.
            let some = lines
                .by_ref()
                .take(200)
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| format!("{file}: {e}"))?;
            if some.is_empty() {
                break;
            }
            read += some.len();
            added += book.together(|book| book.add_jobs(some.iter().map(String::as_str)))?;
        }
        println!("{added} new jobs of {read}");
        return Ok(());
    }
    book.desk = desk()?;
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
    tokio::spawn(network::settle(book.clone()));
    #[cfg(unix)]
    let mut stop = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .map_err(|e| e.to_string())?;
    tokio::select! {
        done = network::run(swarm, book, settings) => done,
        _ = tokio::signal::ctrl_c() => Ok(()),
        _ = stop.recv() => Ok(()),
    }
}
