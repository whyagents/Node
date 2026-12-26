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
    net::TcpListener,
};

use crate::{book::Book, wire};

const MAX_MESSAGE: u64 = 8 * 1024 * 1024;
const MAX_CONNECTIONS: usize = 400;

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

/// Publish the count: any web request gets the same read-only answer.
pub async fn publish(listener: TcpListener, book: SharedBook) {
    while let Ok((mut stream, _)) = listener.accept().await {
        let book = book.clone();
        tokio::spawn(tokio::time::timeout(Duration::from_secs(10), async move {
            let _ = stream.read(&mut [0u8; 2048]).await;
            let count = book
                .lock()
                .map_err(|e| e.to_string())
                .and_then(|b| b.count(now_ms()));
            let (status, body) = match count {
                Ok(count) => ("200 OK", format!("{count:#}\n")),
                Err(_) => ("503 Service Unavailable", "{}\n".to_string()),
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
