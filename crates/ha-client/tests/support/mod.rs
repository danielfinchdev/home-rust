//! An in-process Home Assistant, as small as the tests allow.

use std::collections::{BTreeMap, HashMap};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use ha_client::{Event, Options, Session};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::broadcast;
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

pub const REFRESH_TOKEN: &str = "refresh-secret";
pub const WAIT: Duration = Duration::from_secs(15);

#[derive(Clone)]
enum Push {
    /// Closes every websocket.
    Kick,
    State(String, Value),
    Notification(Value),
}

pub struct State {
    /// Accepts and drops connections, as a dead network would.
    pub offline: bool,
    /// Status and body for `/auth/token`, instead of a token.
    pub token_error: Option<(u16, Value)>,
    pub token_delay: Duration,
    /// Location of a redirect for every request.
    pub redirect: Option<String>,
    pub core_state: &'static str,
    pub access_tokens: Vec<String>,
    pub webhooks: Vec<String>,
    pub states: BTreeMap<String, Value>,
    pub token_requests: Vec<HashMap<String, String>>,
    pub registrations: Vec<Value>,
    /// Every websocket command received.
    pub commands: Vec<Value>,
}

pub struct FakeHa {
    pub url: Url,
    state: Arc<Mutex<State>>,
    push: broadcast::Sender<Push>,
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl FakeHa {
    pub fn start() -> FakeHa {
        let state = Arc::new(Mutex::new(State {
            offline: false,
            token_error: None,
            token_delay: Duration::ZERO,
            redirect: None,
            core_state: "RUNNING",
            access_tokens: vec![],
            webhooks: vec![],
            states: BTreeMap::from([
                (
                    "light.lamp".into(),
                    state("off", json!({"friendly_name": "Lamp"})),
                ),
                (
                    "lock.door".into(),
                    state("locked", json!({"friendly_name": "Door"})),
                ),
                (
                    "sensor.power".into(),
                    state(
                        "12",
                        json!({"friendly_name": "Power", "unit_of_measurement": "W"}),
                    ),
                ),
                ("zone.home".into(), state("0", json!({}))),
            ]),
            token_requests: vec![],
            registrations: vec![],
            commands: vec![],
        }));
        let (push, _) = broadcast::channel(64);
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let (port_sender, port) = channel();
        let shared = (state.clone(), push.clone());
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async {
                let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
                port_sender
                    .send(listener.local_addr().unwrap().port())
                    .unwrap();
                let accept = async {
                    loop {
                        let (stream, _) = listener.accept().await.unwrap();
                        if !lock(&shared.0).offline {
                            tokio::spawn(serve(stream, shared.0.clone(), shared.1.clone()));
                        }
                    }
                };
                tokio::select! { _ = stopped => {}, () = accept => {} }
            });
        });
        let port = port.recv().unwrap();
        FakeHa {
            url: Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap(),
            state,
            push,
            _stop: stop,
        }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        lock(&self.state)
    }

    pub fn kick(&self) {
        let _ = self.push.send(Push::Kick);
    }

    pub fn set_state(&self, entity_id: &str, value: &str) {
        self.state().states.get_mut(entity_id).unwrap()["s"] = value.into();
        let diff = json!({"+": {"s": value, "lc": 2.0}});
        let _ = self.push.send(Push::State(entity_id.into(), diff));
    }

    pub fn notify(&self, message: Value) {
        self.push.send(Push::Notification(message)).ok().unwrap();
    }

    pub fn commands(&self, kind: &str) -> Vec<Value> {
        let state = self.state();
        let matching = state.commands.iter().filter(|c| c["type"] == kind);
        matching.cloned().collect()
    }
}

fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(|error| error.into_inner())
}

pub fn state(value: &str, attributes: Value) -> Value {
    json!({"s": value, "a": attributes, "c": "context", "lc": 1.0})
}

async fn serve(stream: TcpStream, state: Arc<Mutex<State>>, push: broadcast::Sender<Push>) {
    let mut head = vec![0; 8192];
    loop {
        let Ok(length @ 1..) = stream.peek(&mut head).await else {
            return;
        };
        let text = String::from_utf8_lossy(&head[..length]);
        if text.contains("\r\n\r\n") {
            let upgrade = text.to_lowercase().contains("upgrade: websocket");
            return if upgrade && lock(&state).redirect.is_none() {
                serve_websocket(stream, state, push).await
            } else {
                serve_http(stream, state).await
            };
        }
        tokio::time::sleep(Duration::from_millis(1)).await;
    }
}

async fn serve_http(mut stream: TcpStream, state: Arc<Mutex<State>>) {
    let mut request = Vec::new();
    let (head, body) = loop {
        let mut chunk = [0; 4096];
        let Ok(length @ 1..) = stream.read(&mut chunk).await else {
            return;
        };
        request.extend_from_slice(&chunk[..length]);
        let text = String::from_utf8(request.clone()).unwrap();
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let head = head.to_lowercase();
            let expected = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .map_or(0, |value| value.trim().parse().unwrap());
            if body.len() >= expected {
                break (head, body.to_owned());
            }
        }
    };
    let path = head.split(' ').nth(1).unwrap().to_owned();
    let (status, reply, delay) = respond(&path, &head, &body, &mut lock(&state));
    tokio::time::sleep(delay).await;
    let location = lock(&state).redirect.clone();
    let location = location.map_or(String::new(), |url| format!("Location: {url}{path}\r\n"));
    let reply = reply.to_string();
    let response = format!(
        "HTTP/1.1 {status} X\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n{reply}",
        reply.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn respond(path: &str, head: &str, body: &str, state: &mut State) -> (u16, Value, Duration) {
    let now = Duration::ZERO;
    if state.redirect.is_some() {
        return (307, Value::Null, now);
    }
    match path {
        "/auth/providers" => (
            200,
            json!({"providers": [{"type": "homeassistant", "id": null, "name": "x"}]}),
            now,
        ),
        "/auth/token" => {
            let form: HashMap<String, String> = url::form_urlencoded::parse(body.as_bytes())
                .into_owned()
                .collect();
            state.token_requests.push(form.clone());
            if let Some((status, body)) = state.token_error.clone() {
                return (status, body, state.token_delay);
            }
            let is_valid = form["client_id"] == ha_client::CLIENT_ID
                && match form["grant_type"].as_str() {
                    "authorization_code" => form["code"] == "good-code",
                    _ => form["refresh_token"] == REFRESH_TOKEN,
                };
            if !is_valid {
                return (400, json!({"error": "invalid_grant"}), now);
            }
            let token = format!("access-{}", state.token_requests.len());
            state.access_tokens.push(token.clone());
            let mut reply = json!({
                "access_token": token,
                "token_type": "Bearer",
                "expires_in": 1800,
            });
            if form["grant_type"] == "authorization_code" {
                reply["refresh_token"] = REFRESH_TOKEN.into();
            }
            (200, reply, state.token_delay)
        }
        "/auth/revoke" => (200, Value::Null, now),
        "/api/mobile_app/registrations" => {
            let token = head
                .lines()
                .find_map(|line| line.strip_prefix("authorization: bearer "));
            if !token.is_some_and(|token| state.access_tokens.iter().any(|t| t == token)) {
                return (401, Value::Null, now);
            }
            state
                .registrations
                .push(serde_json::from_str(body).unwrap());
            let webhook = format!("hook-{}", state.registrations.len());
            state.webhooks.push(webhook.clone());
            (201, json!({"webhook_id": webhook}), now)
        }
        _ => (404, json!({}), now),
    }
}

async fn serve_websocket(
    stream: TcpStream,
    state: Arc<Mutex<State>>,
    push: broadcast::Sender<Push>,
) {
    let Ok(mut socket) = accept_async(stream).await else {
        return;
    };
    let mut pushes = push.subscribe();
    let hello = json!({"type": "auth_required", "ha_version": "2026.12.0"});
    let _ = socket.send(Message::text(hello.to_string())).await;
    let Some(Ok(Message::Text(auth))) = socket.next().await else {
        return;
    };
    let auth: Value = serde_json::from_str(&auth).unwrap();
    let is_valid = lock(&state)
        .access_tokens
        .iter()
        .any(|token| auth["access_token"] == token.as_str());
    let reply = if is_valid {
        json!({"type": "auth_ok", "ha_version": "2026.12.0"})
    } else {
        json!({"type": "auth_invalid", "message": "Invalid access token or password"})
    };
    let _ = socket.send(Message::text(reply.to_string())).await;
    if !is_valid {
        return;
    }

    let mut entities = None;
    let mut channel = None;
    loop {
        let replies = tokio::select! {
            message = socket.next() => match message {
                Some(Ok(Message::Text(text))) => {
                    let command: Value = serde_json::from_str(&text).unwrap();
                    let mut state = lock(&state);
                    state.commands.push(command.clone());
                    handle(&command, &mut state, &mut entities, &mut channel)
                }
                Some(Ok(_)) => vec![],
                _ => return,
            },
            push = pushes.recv() => match push {
                Ok(Push::Kick) | Err(_) => return,
                Ok(Push::State(id, diff)) => entities
                    .iter()
                    .filter(|(_, ids): &&(Value, Value)| {
                        ids.as_array().unwrap().contains(&id.clone().into())
                    })
                    .map(|(sub, _)| event(sub, json!({"c": {id.clone(): diff}})))
                    .collect(),
                Ok(Push::Notification(message)) => {
                    channel.iter().map(|sub| event(sub, message.clone())).collect()
                }
            },
        };
        for reply in replies {
            let _ = socket.send(Message::text(reply.to_string())).await;
        }
    }
}

fn event(id: &Value, event: Value) -> Value {
    json!({"id": id, "type": "event", "event": event})
}

fn handle(
    command: &Value,
    state: &mut State,
    entities: &mut Option<(Value, Value)>,
    channel: &mut Option<Value>,
) -> Vec<Value> {
    let id = &command["id"];
    let ok = |result: Value| json!({"id": id, "type": "result", "success": true, "result": result});
    let fail = |code: &str| {
        let error = json!({"code": code, "message": "x"});
        vec![json!({"id": id, "type": "result", "success": false, "error": error})]
    };
    let knows_webhook = || {
        let known = |hook: &String| command["webhook_id"] == hook.as_str();
        state.webhooks.iter().any(known)
    };
    match command["type"].as_str().unwrap() {
        "subscribe_entities" => {
            let ids = command["entity_ids"].clone();
            let wanted: serde_json::Map<String, Value> = state
                .states
                .iter()
                .filter(|(id, _)| ids.as_array().unwrap().contains(&id.as_str().into()))
                .map(|(id, state)| (id.clone(), state.clone()))
                .collect();
            *entities = Some((id.clone(), ids));
            vec![ok(Value::Null), event(id, json!({"a": wanted}))]
        }
        "unsubscribe_events" => {
            *entities = None;
            vec![ok(Value::Null)]
        }
        "get_states" => {
            let full = |(id, state): (&String, &Value)| json!({"entity_id": id, "state": state["s"], "attributes": state["a"]});
            vec![ok(state.states.iter().map(full).collect())]
        }
        "get_config" => vec![ok(json!({"state": state.core_state}))],
        "mobile_app/push_notification_channel" if knows_webhook() => {
            *channel = Some(id.clone());
            vec![ok(Value::Null)]
        }
        "mobile_app/push_notification_channel" => fail("not_found"),
        "mobile_app/push_notification_confirm" if command["confirm_id"] == "late" => {
            *channel = None;
            fail("not_found")
        }
        "mobile_app/push_notification_confirm" | "call_service" => vec![ok(Value::Null)],
        _ => fail("unknown_command"),
    }
}

/// A session whose events can be awaited.
pub struct Client {
    pub session: Session,
    events: Receiver<Event>,
}

impl Client {
    pub fn start(options: Options) -> Client {
        let (sender, events) = channel();
        let session = Session::start(options, move |event| {
            let _ = sender.send(event);
        });
        Client { session, events }
    }

    /// Returns the first event that `pick` accepts, skipping the others.
    pub fn wait<T>(&self, what: &str, mut pick: impl FnMut(&Event) -> Option<T>) -> T {
        let deadline = Instant::now() + WAIT;
        let mut seen = Vec::new();
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(event) = self.events.recv_timeout(left) else {
                panic!("no {what} after {seen:?}");
            };
            if let Some(found) = pick(&event) {
                return found;
            }
            seen.push(event);
        }
    }

    pub fn connected(&self) -> Url {
        self.wait("Connected", |event| match event {
            Event::Connected { base, .. } => Some(base.clone()),
            Event::SignedOut => panic!("signed out"),
            _ => None,
        })
    }

    /// The events that arrive within `time`.
    pub fn during(&self, time: Duration) -> Vec<Event> {
        let deadline = Instant::now() + time;
        let mut seen = Vec::new();
        while let Ok(event) = self
            .events
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
        {
            seen.push(event);
        }
        seen
    }
}

pub fn options(urls: &[&Url]) -> Options {
    Options {
        urls: urls.iter().map(|url| (*url).clone()).collect(),
        refresh_token: REFRESH_TOKEN.into(),
        favorites: vec![],
        device: None,
    }
}

pub fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + WAIT;
    while !check() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}
