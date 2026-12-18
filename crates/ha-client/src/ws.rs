use futures_util::stream::FuturesUnordered;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpStream, lookup_host};
use tokio::time::{Duration, sleep, timeout};
use tokio_tungstenite::tungstenite::error::ProtocolError;
use tokio_tungstenite::tungstenite::{self, Message, protocol::WebSocketConfig};
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream, client_async_tls_with_config};
use url::{Host, Url};

use crate::Error;
use crate::http::{CONNECT_TIMEOUT, root_cause};
use crate::urls::endpoint;

/// Home Assistant sends all the states of a big installation in one frame.
const MAX_MESSAGE: usize = 64 * 1024 * 1024;
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const SEND_TIMEOUT: Duration = Duration::from_secs(10);
const NEXT_ADDRESS_AFTER: Duration = Duration::from_millis(250);

pub(crate) type Socket = WebSocketStream<MaybeTlsStream<TcpStream>>;

/// Opens an authenticated websocket and returns it with the server version.
/// `Error::Auth` means that the access token was refused.
pub(crate) async fn open(base: &Url, access_token: &str) -> Result<(Socket, String), Error> {
    let tcp = timeout(CONNECT_TIMEOUT, connect(base))
        .await
        .map_err(|_| timed_out())??;
    timeout(HANDSHAKE_TIMEOUT, authenticate(base, access_token, tcp))
        .await
        .map_err(|_| timed_out())?
}

/// Tries every address of the host, a little apart, and keeps the first that
/// answers: an unreachable IPv6 address must not hide a working IPv4 one.
async fn connect(base: &Url) -> Result<TcpStream, Error> {
    let port = base.port_or_known_default().ok_or(Error::InvalidUrl)?;
    let mut addresses: Vec<_> = match base.host().ok_or(Error::InvalidUrl)? {
        Host::Ipv4(ip) => vec![(ip, port).into()],
        Host::Ipv6(ip) => vec![(ip, port).into()],
        Host::Domain(name) => lookup_host((name, port)).await.map_err(io)?.collect(),
    };
    addresses.sort_by_key(|address| address.is_ipv6());
    let mut attempts: FuturesUnordered<_> = (0..)
        .zip(addresses)
        .map(|(index, address)| async move {
            sleep(NEXT_ADDRESS_AFTER * index).await;
            TcpStream::connect(address).await
        })
        .collect();
    let mut failure = Error::Network("host not found".into());
    while let Some(result) = attempts.next().await {
        match result {
            Ok(stream) => return Ok(stream),
            Err(error) => failure = io(error),
        }
    }
    Err(failure)
}

async fn authenticate(
    base: &Url,
    access_token: &str,
    tcp: TcpStream,
) -> Result<(Socket, String), Error> {
    let mut url = endpoint(base, "/api/websocket");
    let scheme = if base.scheme() == "https" {
        "wss"
    } else {
        "ws"
    };
    url.set_scheme(scheme).map_err(|()| Error::InvalidUrl)?;
    let mut config = WebSocketConfig::default();
    config.read_buffer_size = 16 * 1024;
    config.write_buffer_size = 0;
    config.max_message_size = Some(MAX_MESSAGE);
    config.max_frame_size = Some(MAX_MESSAGE);
    let (mut socket, _) = client_async_tls_with_config(url.as_str(), tcp, Some(config), None)
        .await
        .map_err(failed)?;

    if receive(&mut socket).await?["type"] != "auth_required" {
        return Err(Error::NotHomeAssistant);
    }
    let auth = json!({"type": "auth", "access_token": access_token});
    send(&mut socket, Message::text(auth.to_string())).await?;
    let reply = receive(&mut socket).await?;
    match reply["type"].as_str() {
        Some("auth_ok") => {
            let version = reply["ha_version"].as_str().unwrap_or_default();
            Ok((socket, version.to_owned()))
        }
        Some("auth_invalid") => Err(Error::Auth),
        _ => Err(Error::Protocol("unexpected reply to auth".into())),
    }
}

async fn receive(socket: &mut Socket) -> Result<Value, Error> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => {
                return serde_json::from_str(&text)
                    .map_err(|_| Error::Protocol("invalid JSON".into()));
            }
            Some(Ok(Message::Close(_))) | None => return Err(closed()),
            Some(Ok(_)) => {}
            Some(Err(error)) => return Err(failed(error)),
        }
    }
}

pub(crate) async fn send(socket: &mut Socket, message: Message) -> Result<(), Error> {
    timeout(SEND_TIMEOUT, socket.send(message))
        .await
        .map_err(|_| timed_out())?
        .map_err(failed)
}

pub(crate) fn closed() -> Error {
    Error::Network("connection closed".into())
}

fn timed_out() -> Error {
    Error::Network("timed out".into())
}

fn io(error: std::io::Error) -> Error {
    Error::Network(error.to_string())
}

pub(crate) fn failed(error: tungstenite::Error) -> Error {
    match error {
        tungstenite::Error::Http(response) => {
            Error::Protocol(format!("HTTP {}", response.status().as_u16()))
        }
        tungstenite::Error::Io(_) | tungstenite::Error::Tls(_) => {
            Error::Network(root_cause(&error))
        }
        tungstenite::Error::ConnectionClosed
        | tungstenite::Error::AlreadyClosed
        | tungstenite::Error::Protocol(
            ProtocolError::ResetWithoutClosingHandshake | ProtocolError::HandshakeIncomplete,
        ) => closed(),
        _ => Error::Protocol(error.to_string()),
    }
}
