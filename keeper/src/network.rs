//! The network side: wait for WHY Node computers and answer them.
//!
//! There is no local discovery, and nothing is dialled except the relay, and
//! that only when its address is given.

use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::Duration,
};

use futures::StreamExt;
use libp2p::{
    identify,
    identity::Keypair,
    noise, ping, rendezvous, request_response,
    swarm::{NetworkBehaviour, SwarmEvent},
    tcp, yamux, Multiaddr, PeerId, StreamProtocol, Swarm, SwarmBuilder,
};
use serde_json::Value;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
};

use crate::{
    atp::{agent_id, sign_canonical},
    book::Book,
    desk, wire,
};

const MAX_MESSAGE: u64 = 8 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 400;
const PAYMENTS_PER_PAGE: i64 = 1_000;
/// An answer is 16 KB at most, and a little more once it is written as JSON.
const MAX_POST: usize = 64 * 1024;
/// Messages that arrive at the same time. The machine has little memory.
const MAX_MESSAGES: usize = 256;
/// A whole message is 20 KB or so. Whoever takes longer makes room for others.
const MESSAGE_TIME: Duration = Duration::from_secs(3);
const BUSY: &[u8] =
    b"HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\nconnection: close\r\n\r\n";

pub type SharedBook = Arc<Mutex<Book>>;

#[derive(NetworkBehaviour)]
pub struct Keeper {
    messages: request_response::json::Behaviour<Value, Value>,
    identify: identify::Behaviour,
    ping: ping::Behaviour,
    rendezvous: rendezvous::client::Behaviour,
}

pub struct Settings {
    pub listen: Multiaddr,
    /// The address other computers reach the keeper at.
    pub public: Option<Multiaddr>,
    /// The relay, ending in /p2p/ID. Without it the keeper joins no network.
    pub relay: Option<Multiaddr>,
}

pub fn now_ms() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

/// The keeper's own name on the network, made on its first day.
pub fn identity(folder: &Path) -> Result<Keypair, String> {
    let path = folder.join("keeper.key");
    if path.exists() {
        let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
        return Keypair::from_protobuf_encoding(&bytes).map_err(|e| e.to_string());
    }
    let key = Keypair::generate_ed25519();
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(&path).map_err(|e| e.to_string())?;
    let bytes = key.to_protobuf_encoding().map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut file, &bytes).map_err(|e| e.to_string())?;
    file.sync_all().map_err(|e| e.to_string())?;
    Ok(key)
}

pub fn build(key: Keypair, settings: &Settings) -> Result<Swarm<Keeper>, String> {
    let mut swarm = SwarmBuilder::with_existing_identity(key)
        .with_tokio()
        .with_tcp(
            tcp::Config::default().nodelay(true),
            noise::Config::new,
            yamux::Config::default,
        )
        .map_err(|e| e.to_string())?
        .with_dns()
        .map_err(|e| e.to_string())?
        .with_behaviour(|key| Keeper {
            messages: request_response::Behaviour::with_codec(
                request_response::json::codec::Codec::default()
                    .set_request_size_maximum(MAX_MESSAGE)
                    .set_response_size_maximum(MAX_MESSAGE),
                [(
                    StreamProtocol::new(wire::PROTOCOL),
                    request_response::ProtocolSupport::Full,
                )],
                request_response::Config::default(),
            ),
            identify: identify::Behaviour::new(
                identify::Config::new(wire::PROTOCOL.to_string(), key.public())
                    .with_agent_version(format!("WHY-Keeper/{}", env!("CARGO_PKG_VERSION"))),
            ),
            ping: ping::Behaviour::default(),
            rendezvous: rendezvous::client::Behaviour::new(key.clone()),
        })
        .map_err(|e| e.to_string())?
        .with_swarm_config(|c| c.with_idle_connection_timeout(Duration::from_secs(3600)))
        .build();
    swarm
        .listen_on(settings.listen.clone())
        .map_err(|e| e.to_string())?;
    if let Some(public) = &settings.public {
        swarm.add_external_address(public.clone());
    }
    Ok(swarm)
}

fn relay_id(address: &Multiaddr) -> Option<PeerId> {
    address.iter().find_map(|part| match part {
        libp2p::multiaddr::Protocol::P2p(id) => Some(id),
        _ => None,
    })
}

pub async fn run(
    mut swarm: Swarm<Keeper>,
    book: SharedBook,
    settings: Settings,
) -> Result<(), String> {
    let relay = match &settings.relay {
        Some(address) => Some((
            relay_id(address).ok_or("the relay address must end in /p2p/ID")?,
            address.clone(),
        )),
        None => None,
    };
    let namespace =
        rendezvous::Namespace::new(wire::NAMESPACE.to_string()).map_err(|e| e.to_string())?;
    let mut redial = tokio::time::interval(Duration::from_secs(15));
    let mut announce = tokio::time::interval(Duration::from_secs(3600));
    loop {
        tokio::select! {
            _ = redial.tick() => if let Some((id, address)) = &relay {
                if !swarm.is_connected(id) {
                    if let Err(error) = swarm.dial(address.clone()) { eprintln!("relay: {error}"); }
                }
            },
            _ = announce.tick() => if let Some((id, _)) = &relay {
                if swarm.is_connected(id) { register(&mut swarm, &namespace, *id); }
            },
            event = swarm.select_next_some() => match event {
                SwarmEvent::NewListenAddr { address, .. } => {
                    eprintln!("listening on {address}/p2p/{}", swarm.local_peer_id());
                }
                SwarmEvent::ConnectionEstablished { peer_id, .. } => {
                    if relay.as_ref().is_some_and(|(id, _)| *id == peer_id) {
                        register(&mut swarm, &namespace, peer_id);
                    } else if swarm.connected_peers().count() > MAX_CONNECTIONS {
                        let _ = swarm.disconnect_peer_id(peer_id);
                    }
                }
                SwarmEvent::Behaviour(KeeperEvent::Rendezvous(event)) => eprintln!("relay: {event:?}"),
                SwarmEvent::Behaviour(KeeperEvent::Messages(request_response::Event::Message {
                    peer,
                    message: request_response::Message::Request { request, channel, .. },
                    ..
                })) => {
                    let answer = {
                        let mut book = book.lock().map_err(|e| e.to_string())?;
                        book.together(|book| wire::answer(book, request, now_ms()))
                    };
                    match answer {
                        Ok(Some(answer)) => {
                            let _ = swarm.behaviour_mut().messages.send_response(channel, answer);
                        }
                        Ok(None) => {}
                        // The book could not be written. Give no answer, so the
                        // sender offers the same records again.
                        Err(error) => eprintln!("book: {error} (from {peer})"),
                    }
                }
                _ => {}
            }
        }
    }
}

fn register(swarm: &mut Swarm<Keeper>, namespace: &rendezvous::Namespace, relay: PeerId) {
    if let Err(error) = swarm
        .behaviour_mut()
        .rendezvous
        .register(namespace.clone(), relay, None)
    {
        eprintln!("relay: could not register: {error}");
    }
}

/// The count with the keeper's signature over everything else in it.
pub fn signed_count(book: &Book, key: &Keypair) -> Result<Value, String> {
    let mut count = book.count(now_ms())?;
    count["keeper"] = agent_id(&key.public()).into();
    count["signature"] = sign_canonical(key, &count)?.into();
    Ok(count)
}

/// `/` is the signed count, `/payments?after=N` every payment behind it,
/// `/evidence?result=ID` the signed originals of one result, and, from the first
/// time the keeper took them, `/wallets?after=N` the addresses computers gave. All
/// read-only.
fn page(book: &Book, key: &Keypair, path: &str) -> Result<Option<Value>, String> {
    if path == "/" {
        signed_count(book, key).map(Some)
    } else if path == "/payments" {
        book.payments(0, PAYMENTS_PER_PAGE).map(Some)
    } else if let Some(after) = path.strip_prefix("/payments?after=") {
        match after.parse() {
            Ok(after) => book.payments(after, PAYMENTS_PER_PAGE).map(Some),
            Err(_) => Ok(None),
        }
    } else if let Some(after) = path
        .strip_prefix("/wallets?after=")
        .filter(|_| book.shows_wallets())
    {
        match after.parse() {
            Ok(after) => book.wallets(after, PAYMENTS_PER_PAGE).map(Some),
            Err(_) => Ok(None),
        }
    } else if let Some(id) = path.strip_prefix("/evidence?result=") {
        // Ids look like sha256:…, and some programs write the colon in another way.
        book.evidence(&id.replace("%3A", ":"))
    } else {
        Ok(None)
    }
}

/// What is asked for, and what of the body came with it.
struct Request {
    method: String,
    path: String,
    length: usize,
    body: Vec<u8>,
}

async fn request(stream: &mut TcpStream) -> Option<Request> {
    let mut read = Vec::new();
    let mut part = [0u8; 4096];
    let end = loop {
        if let Some(end) = read.windows(4).position(|four| four == b"\r\n\r\n") {
            break end;
        }
        let more = stream.read(&mut part).await.ok()?;
        read.extend_from_slice(&part[..more]);
        if more == 0 || read.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&read[..end]).to_string();
    let mut first = head.split(' ');
    Some(Request {
        method: first.next()?.to_string(),
        path: first.next()?.to_string(),
        length: head
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .map_or(Some(0), |(_, length)| length.trim().parse().ok())?,
        body: read.split_off(end + 4),
    })
}

/// The rest of a message for the job desk.
async fn message(stream: &mut TcpStream, request: Request) -> Option<Value> {
    let Request {
        length, mut body, ..
    } = request;
    if length > MAX_POST {
        return None;
    }
    let mut part = [0u8; 4096];
    while body.len() < length {
        let more = stream.read(&mut part).await.ok()?;
        if more == 0 {
            return None;
        }
        body.extend_from_slice(&part[..more]);
    }
    body.truncate(length);
    serde_json::from_slice(&body).ok()
}

/// Settle what is due, every minute.
pub async fn settle(book: SharedBook) {
    let mut minute = tokio::time::interval(Duration::from_secs(60));
    loop {
        minute.tick().await;
        let settled = book
            .lock()
            .map_err(|e| e.to_string())
            .and_then(|mut book| book.together(|book| book.settle(now_ms())));
        match settled {
            Ok(0) => {}
            Ok(paid) => eprintln!("desk: {paid} answers paid"),
            Err(error) => eprintln!("desk: {error}"),
        }
    }
}

pub async fn publish(listener: TcpListener, book: SharedBook, key: Keypair) {
    let key = Arc::new(key);
    let messages = Arc::new(tokio::sync::Semaphore::new(MAX_MESSAGES));
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(100)).await;
            continue;
        };
        let (book, key, messages) = (book.clone(), key.clone(), messages.clone());
        tokio::spawn(tokio::time::timeout(Duration::from_secs(10), async move {
            let Some(request) = request(&mut stream).await else {
                return;
            };
            let answer = if (request.method.as_str(), request.path.as_str()) == ("POST", "/desk") {
                // Only messages are counted, so slow senders never keep anybody from the count.
                let Ok(_one) = messages.try_acquire() else {
                    let _ = stream.write_all(BUSY).await;
                    return;
                };
                let message =
                    tokio::time::timeout(MESSAGE_TIME, message(&mut stream, request)).await;
                match message.ok().flatten() {
                    None => Ok(None),
                    Some(message) => book.lock().map_err(|e| e.to_string()).and_then(|mut book| {
                        book.together(|book| desk::answer(book, &message, now_ms()))
                            .map(Some)
                    }),
                }
            } else {
                book.lock()
                    .map_err(|e| e.to_string())
                    .and_then(|book| page(&book, &key, &request.path))
            };
            let (status, body) = match answer {
                Ok(Some(answer)) => ("200 OK", format!("{answer:#}\n")),
                Ok(None) => ("404 Not Found", "{}\n".to_string()),
                Err(error) => {
                    eprintln!("page: {error}");
                    ("503 Service Unavailable", "{}\n".to_string())
                }
            };
            let _ = stream
                .write_all(
                    format!(
                        "HTTP/1.1 {status}\r\ncontent-type: application/json\r\n\
                         access-control-allow-origin: *\r\ncontent-length: {}\r\n\
                         connection: close\r\n\r\n{body}",
                        body.len()
                    )
                    .as_bytes(),
                )
                .await;
        }));
    }
}
