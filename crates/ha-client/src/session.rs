use std::cell::RefCell;
use std::collections::HashMap;
use std::future::{Future, pending};
use std::pin::Pin;
use std::rc::Rc;
use std::thread::{self, JoinHandle};

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::value::RawValue;
use serde_json::{Value, json};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{Notify, oneshot};
use tokio::task::{LocalSet, spawn_local};
use tokio::time::{Duration, Instant, sleep_until};
use tokio_tungstenite::tungstenite::Message;
use url::Url;

use crate::entities::{Activation, FullState, Store, activation, is_entity_id, list};
use crate::http::{TokenError, client, register};
use crate::tokens::Tokens;
use crate::ws::{self, Socket};
use crate::{Device, Entity, Error, Event, Options};

const MAX_BACKOFF: f32 = 60.0;
/// A connection that lasted this long clears the backoff.
const STABLE_AFTER: Duration = Duration::from_secs(30);
const PING_EVERY: Duration = Duration::from_secs(30);
const PONG_TIMEOUT: Duration = Duration::from_secs(10);
/// Groups bursts of state changes into one event.
const COALESCE: Duration = Duration::from_millis(100);
/// An action that waited longer than this for a connection is dropped: a light
/// must not switch by itself long after the click.
const STALE_ACTION: Duration = Duration::from_secs(5);
const STARTUP_RETRY: Duration = Duration::from_secs(15);
const MAX_PUSH_FAILURES: u32 = 5;
const DROP_WAIT: Duration = Duration::from_millis(500);

type Callback<T> = Box<dyn FnOnce(Result<T, Error>) + Send>;

/// Calls back exactly once: an unanswered reply fails when dropped.
struct Reply<T>(Option<Callback<T>>);

impl<T> Reply<T> {
    fn new(callback: impl FnOnce(Result<T, Error>) + Send + 'static) -> Self {
        Self(Some(Box::new(callback)))
    }

    fn send(mut self, result: Result<T, Error>) {
        if let Some(callback) = self.0.take() {
            callback(result);
        }
    }
}

impl<T> Drop for Reply<T> {
    fn drop(&mut self) {
        if let Some(callback) = self.0.take() {
            callback(Err(ws::closed()));
        }
    }
}

enum Command {
    Favorites(Vec<String>),
    Activate(String, Instant),
    List(Reply<Vec<Entity>>),
}

struct TokenRequest {
    force: bool,
    reply: Reply<(String, u64)>,
}

/// A connection to Home Assistant that keeps itself alive.
///
/// Callbacks run on the session thread, so they must not block.
pub struct Session {
    commands: UnboundedSender<Command>,
    tokens: UnboundedSender<TokenRequest>,
    reconnect: std::sync::Arc<Notify>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl Session {
    pub fn start(options: Options, on_event: impl Fn(Event) + Send + 'static) -> Session {
        let (commands, command_queue) = unbounded_channel();
        let (tokens, token_queue) = unbounded_channel();
        let (stop, stopped) = oneshot::channel();
        let reconnect = std::sync::Arc::new(Notify::new());
        let signal = reconnect.clone();
        let thread = thread::Builder::new()
            .name("ha-client".into())
            .spawn(move || {
                run(
                    options,
                    on_event,
                    command_queue,
                    token_queue,
                    signal,
                    stopped,
                )
            })
            .ok();
        Session {
            commands,
            tokens,
            reconnect,
            stop: Some(stop),
            thread,
        }
    }

    pub fn set_favorites(&self, favorites: Vec<String>) {
        let _ = self.commands.send(Command::Favorites(favorites));
    }

    /// Runs the default action of an entity. Ignored while offline.
    pub fn activate(&self, entity_id: String) {
        let _ = self
            .commands
            .send(Command::Activate(entity_id, Instant::now()));
    }

    /// Replies with an access token and the seconds it has left. `force` asks
    /// Home Assistant for a new one.
    pub fn access_token(
        &self,
        force: bool,
        reply: impl FnOnce(Result<(String, u64), Error>) + Send + 'static,
    ) {
        let reply = Reply::new(reply);
        let _ = self.tokens.send(TokenRequest { force, reply });
    }

    /// Replies with the entities that can be favourites, sorted by name.
    pub fn list_entities(&self, reply: impl FnOnce(Result<Vec<Entity>, Error>) + Send + 'static) {
        let _ = self.commands.send(Command::List(Reply::new(reply)));
    }

    /// Connects again now, from the preferred URL. For use after a resume.
    pub fn reconnect(&self) {
        self.reconnect.notify_one();
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.take();
        let Some(thread) = self.thread.take() else {
            return;
        };
        // Dropped from a callback: the thread ends once the callback returns.
        if thread.thread().id() == thread::current().id() {
            return;
        }
        let deadline = std::time::Instant::now() + DROP_WAIT;
        while !thread.is_finished() && std::time::Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
    }
}

struct Context {
    emit: Box<dyn Fn(Event)>,
    http: reqwest::Client,
    urls: Vec<Url>,
    tokens: Tokens,
    device: Option<Device>,
    webhook: RefCell<Option<String>>,
    favorites: RefCell<Vec<String>>,
    reconnect: std::sync::Arc<Notify>,
}

fn run(
    options: Options,
    on_event: impl Fn(Event) + 'static,
    commands: UnboundedReceiver<Command>,
    mut token_queue: UnboundedReceiver<TokenRequest>,
    reconnect: std::sync::Arc<Notify>,
    stopped: oneshot::Receiver<()>,
) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .thread_keep_alive(Duration::from_secs(2))
        .build();
    let (runtime, http) = match (runtime, client()) {
        (Ok(runtime), Ok(http)) => (runtime, http),
        (Err(error), _) => {
            let reason = Error::Network(error.to_string());
            return on_event(Event::Disconnected { reason });
        }
        (_, Err(reason)) => return on_event(Event::Disconnected { reason }),
    };

    let mut urls = options.urls;
    let mut index = 0;
    while index < urls.len() {
        if urls[..index].contains(&urls[index]) {
            urls.remove(index);
        } else {
            index += 1;
        }
    }
    let mut device = options.device;
    let webhook = device.as_mut().and_then(|device| device.webhook_id.take());
    let context = Rc::new(Context {
        emit: Box::new(on_event),
        tokens: Tokens::new(http.clone(), urls.clone(), options.refresh_token),
        http,
        urls,
        device,
        webhook: RefCell::new(webhook),
        favorites: RefCell::new(clean(options.favorites)),
        reconnect,
    });

    let local = LocalSet::new();
    local.block_on(&runtime, async move {
        let serve_tokens = async {
            while let Some(TokenRequest { force, reply }) = token_queue.recv().await {
                let context = context.clone();
                spawn_local(async move { reply.send(context.tokens.get(force).await) });
            }
            pending::<()>().await
        };
        tokio::select! {
            _ = stopped => {}
            () = serve_tokens => {}
            () = stay_connected(&context, commands) => {}
        }
    });
    drop(local);
    // Do not wait for a DNS lookup that is still running.
    runtime.shutdown_background();
}

fn clean(mut favorites: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    favorites.retain(|id| is_entity_id(id) && seen.insert(id.clone()));
    favorites
}

/// Why a connection, or an attempt, ended.
enum End {
    Lost(Error),
    Reconnect,
    SignedOut,
}

impl From<Error> for End {
    fn from(error: Error) -> Self {
        End::Lost(error)
    }
}

async fn stay_connected(context: &Rc<Context>, mut commands: UnboundedReceiver<Command>) {
    let rejected = || context.tokens.rejected_signal.notified();
    let mut failures = 0;
    loop {
        (context.emit)(Event::Connecting);
        let attempt = tokio::select! {
            attempt = connect(context) => attempt,
            () = rejected() => Err(End::SignedOut),
        };
        let end = match attempt {
            Ok((socket, base, ha_version)) => {
                // A request made during the attempt is already satisfied.
                tokio::select! {
                    biased;
                    () = context.reconnect.notified() => {}
                    () = std::future::ready(()) => {}
                }
                context.tokens.current.replace(Some(base.clone()));
                (context.emit)(Event::Connected {
                    base: base.clone(),
                    ha_version,
                });
                let since = Instant::now();
                let end = Connection::new(context.clone(), socket, base)
                    .run(&mut commands)
                    .await;
                context.tokens.current.replace(None);
                if since.elapsed() >= STABLE_AFTER {
                    failures = 0;
                }
                end
            }
            Err(end) => end,
        };
        match end {
            End::Reconnect => {
                failures = 0;
                continue;
            }
            End::SignedOut => break,
            End::Lost(reason) => (context.emit)(Event::Disconnected { reason }),
        }

        let retry_at = Instant::now() + backoff(failures);
        failures += 1;
        let signed_out = loop {
            tokio::select! {
                () = sleep_until(retry_at) => break false,
                () = context.reconnect.notified() => {
                    failures = 0;
                    break false;
                }
                () = rejected() => break true,
                Some(command) = commands.recv() => offline(context, command, ws::closed()),
            }
        };
        if signed_out {
            break;
        }
    }

    (context.emit)(Event::SignedOut);
    while let Some(command) = commands.recv().await {
        offline(context, command, Error::Auth);
    }
    pending().await
}

fn backoff(failures: u32) -> Duration {
    let seconds = 2f32.powi(failures.min(6) as i32) * (0.8 + 0.4 * fastrand::f32());
    Duration::from_secs_f32(seconds.clamp(1.0, MAX_BACKOFF))
}

fn offline(context: &Context, command: Command, error: Error) {
    match command {
        Command::Favorites(favorites) => {
            context.favorites.replace(clean(favorites));
        }
        Command::Activate(..) => {}
        Command::List(reply) => reply.send(Err(error)),
    }
}

/// Connects to the first URL that works.
async fn connect(context: &Context) -> Result<(Socket, Url, String), End> {
    let mut rejections = 0;
    let mut failure = None;
    for base in &context.urls {
        match connect_to(context, base).await {
            Ok((socket, version)) => return Ok((socket, base.clone(), version)),
            Err(TokenError::Rejected) => {
                rejections += 1;
                failure = Some(Error::Auth);
            }
            Err(TokenError::Denied) => failure = Some(Error::Auth),
            Err(TokenError::Other(error)) => {
                failure.get_or_insert(error);
            }
        }
    }
    // On another network, a stranger's server may answer at the home address.
    if rejections > 0 && rejections == context.urls.len() {
        context.tokens.reject();
        return Err(End::SignedOut);
    }
    Err(End::Lost(failure.unwrap_or(Error::InvalidUrl)))
}

async fn connect_to(context: &Context, base: &Url) -> Result<(Socket, String), TokenError> {
    let mut force = false;
    loop {
        let token = context.tokens.get_via(base, force).await?;
        match ws::open(base, &token).await {
            Ok(connected) => return Ok(connected),
            // The cached token may be older than a revocation. A new one tells.
            Err(Error::Auth) if !force => force = true,
            Err(error) => return Err(TokenError::Other(error)),
        }
    }
}

#[derive(Deserialize)]
struct Incoming<'a> {
    #[serde(default)]
    id: u64,
    #[serde(rename = "type")]
    kind: &'a str,
    #[serde(default)]
    success: bool,
    #[serde(borrow)]
    result: Option<&'a RawValue>,
    #[serde(borrow)]
    event: Option<&'a RawValue>,
    error: Option<Value>,
}

/// What to do with the result of a command.
enum Pending {
    List(Reply<Vec<Entity>>),
    ActivateByState(String),
    PushChannel,
    PushConfirm,
    /// Checks if Home Assistant has started, after a push channel error.
    PushDiagnosis {
        webhook_unknown: bool,
    },
}

type Registration = Pin<Box<dyn Future<Output = Result<String, Error>>>>;

struct Connection {
    context: Rc<Context>,
    socket: Socket,
    base: Url,
    last_id: u64,
    pending: HashMap<u64, Pending>,

    entities_id: Option<u64>,
    store: Store,
    emit_at: Option<Instant>,
    emitted: Option<Vec<Entity>>,

    push_id: Option<u64>,
    push_retry_at: Option<Instant>,
    push_failures: u32,
    reregistered: bool,
    registration: Option<Registration>,
}

impl Connection {
    fn new(context: Rc<Context>, socket: Socket, base: Url) -> Self {
        Self {
            context,
            socket,
            base,
            last_id: 0,
            pending: HashMap::new(),
            entities_id: None,
            store: Store::default(),
            emit_at: None,
            emitted: None,
            push_id: None,
            push_retry_at: None,
            push_failures: 0,
            reregistered: false,
            registration: None,
        }
    }

    async fn run(mut self, commands: &mut UnboundedReceiver<Command>) -> End {
        match self.serve(commands).await {
            Ok(end) => end,
            Err(error) => End::Lost(error),
        }
    }

    async fn serve(&mut self, commands: &mut UnboundedReceiver<Command>) -> Result<End, Error> {
        let context = self.context.clone();
        let mut check_at = Instant::now() + PING_EVERY;
        let mut awaiting_pong = false;
        self.subscribe_entities().await?;
        self.open_push_channel().await?;
        loop {
            tokio::select! {
                message = self.socket.next() => {
                    awaiting_pong = false;
                    check_at = Instant::now() + PING_EVERY;
                    match message {
                        Some(Ok(Message::Text(text))) => self.receive(&text).await?,
                        Some(Ok(Message::Close(_))) | None => return Err(ws::closed()),
                        Some(Ok(_)) => {}
                        Some(Err(error)) => return Err(ws::failed(error)),
                    }
                }
                Some(command) = commands.recv() => self.command(command).await?,
                () = context.reconnect.notified() => return Ok(End::Reconnect),
                () = context.tokens.rejected_signal.notified() => return Ok(End::SignedOut),
                () = sleep_until(check_at) => {
                    if awaiting_pong {
                        return Err(Error::Network("no reply to ping".into()));
                    }
                    ws::send(&mut self.socket, Message::Ping(Default::default())).await?;
                    awaiting_pong = true;
                    check_at = Instant::now() + PONG_TIMEOUT;
                }
                () = at(self.emit_at) => self.emit_states(),
                () = at(self.push_retry_at) => {
                    self.push_retry_at = None;
                    self.open_push_channel().await?;
                }
                result = async { self.registration.as_mut().unwrap().await },
                    if self.registration.is_some() =>
                {
                    self.registration = None;
                    self.registered(result).await?;
                }
            }
        }
    }

    async fn request(&mut self, mut message: Value, then: Option<Pending>) -> Result<u64, Error> {
        self.last_id += 1;
        message["id"] = self.last_id.into();
        if let Some(then) = then {
            self.pending.insert(self.last_id, then);
        }
        ws::send(&mut self.socket, Message::text(message.to_string())).await?;
        Ok(self.last_id)
    }

    async fn command(&mut self, command: Command) -> Result<(), Error> {
        match command {
            Command::Favorites(favorites) => {
                let favorites = clean(favorites);
                if *self.context.favorites.borrow() != favorites {
                    self.context.favorites.replace(favorites);
                    self.subscribe_entities().await?;
                }
            }
            Command::Activate(entity_id, asked_at) => {
                if asked_at.elapsed() < STALE_ACTION && is_entity_id(&entity_id) {
                    self.activate(entity_id).await?;
                }
            }
            Command::List(reply) => {
                let then = Some(Pending::List(reply));
                self.request(json!({"type": "get_states"}), then).await?;
            }
        }
        Ok(())
    }

    async fn activate(&mut self, entity_id: String) -> Result<(), Error> {
        match activation(&entity_id, self.store.state(&entity_id)) {
            Activation::Call(domain, service) => self.call(domain, service, &entity_id).await,
            Activation::NeedsState => {
                let then = Some(Pending::ActivateByState(entity_id));
                self.request(json!({"type": "get_states"}), then).await?;
                Ok(())
            }
            Activation::Nothing => Ok(()),
        }
    }

    async fn call(&mut self, domain: &str, service: &str, entity_id: &str) -> Result<(), Error> {
        let message = json!({
            "type": "call_service",
            "domain": domain,
            "service": service,
            "target": {"entity_id": entity_id},
        });
        self.request(message, None).await?;
        Ok(())
    }

    async fn receive(&mut self, text: &str) -> Result<(), Error> {
        let Ok(message) = serde_json::from_str::<Incoming>(text) else {
            return Ok(());
        };
        match message.kind {
            "event" => {
                let Some(event) = message.event else {
                    return Ok(());
                };
                if Some(message.id) == self.entities_id {
                    if let Ok(event) = serde_json::from_str(event.get()) {
                        self.store.apply(event);
                        self.emit_at.get_or_insert(Instant::now() + COALESCE);
                    }
                } else if Some(message.id) == self.push_id
                    && let Ok(event) = serde_json::from_str(event.get())
                {
                    self.notify(event).await?;
                }
            }
            "result" => {
                if let Some(pending) = self.pending.remove(&message.id) {
                    self.finish(pending, message).await?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    async fn finish(&mut self, pending: Pending, message: Incoming<'_>) -> Result<(), Error> {
        let states = || -> Option<Vec<FullState>> {
            let result = message.result.filter(|_| message.success)?;
            serde_json::from_str(result.get()).ok()
        };
        let code = || {
            let error = message.error.as_ref()?;
            error["code"].as_str()
        };
        match pending {
            Pending::List(reply) => {
                let error = || Error::Protocol("could not list the entities".into());
                reply.send(states().map(list).ok_or_else(error));
            }
            Pending::ActivateByState(entity_id) => {
                let states = states().unwrap_or_default();
                let state = states.iter().find(|state| state.entity_id == entity_id);
                if let Some(state) = state
                    && let Activation::Call(domain, service) =
                        activation(&entity_id, Some(&state.state))
                {
                    self.call(domain, service, &entity_id).await?;
                }
            }
            Pending::PushChannel if message.success => self.push_failures = 0,
            Pending::PushChannel => {
                self.push_id = None;
                let then = Pending::PushDiagnosis {
                    webhook_unknown: matches!(code(), Some("not_found" | "unauthorized")),
                };
                self.request(json!({"type": "get_config"}), Some(then))
                    .await?;
            }
            // Home Assistant closes the channel when a confirmation is late.
            Pending::PushConfirm if !message.success => self.open_push_channel().await?,
            Pending::PushConfirm => {}
            Pending::PushDiagnosis { webhook_unknown } => {
                let config: Value = message
                    .result
                    .and_then(|result| serde_json::from_str(result.get()).ok())
                    .unwrap_or_default();
                // Registrations are loaded late during startup, so an unknown
                // webhook only means something once Home Assistant is running.
                if config["state"].as_str().is_some_and(|s| s != "RUNNING") {
                    self.push_retry_at = Some(Instant::now() + STARTUP_RETRY);
                } else if webhook_unknown && !self.reregistered {
                    self.reregistered = true;
                    self.context.webhook.replace(None);
                    self.open_push_channel().await?;
                } else {
                    self.retry_push_later();
                }
            }
        }
        Ok(())
    }

    async fn subscribe_entities(&mut self) -> Result<(), Error> {
        if let Some(subscription) = self.entities_id.take() {
            let message = json!({"type": "unsubscribe_events", "subscription": subscription});
            self.request(message, None).await?;
        }
        self.store = Store::default();
        self.emit_at = None;
        self.emitted = None;
        let favorites = self.context.favorites.borrow().clone();
        // An empty list would subscribe to every entity.
        if favorites.is_empty() {
            self.emit_states();
            return Ok(());
        }
        let message = json!({"type": "subscribe_entities", "entity_ids": favorites});
        self.entities_id = Some(self.request(message, None).await?);
        Ok(())
    }

    fn emit_states(&mut self) {
        self.emit_at = None;
        let states = self.store.entities(&self.context.favorites.borrow());
        if self.emitted.as_ref() != Some(&states) {
            self.emitted = Some(states.clone());
            (self.context.emit)(Event::States(states));
        }
    }

    /// Subscribes to notifications, registering this device first if needed.
    async fn open_push_channel(&mut self) -> Result<(), Error> {
        if self.context.device.is_none() || self.registration.is_some() {
            return Ok(());
        }
        let webhook = self.context.webhook.borrow().clone();
        if let Some(webhook) = webhook {
            let message = json!({
                "type": "mobile_app/push_notification_channel",
                "webhook_id": webhook,
                "support_confirm": true,
            });
            let then = Some(Pending::PushChannel);
            self.push_id = Some(self.request(message, then).await?);
            return Ok(());
        }
        let context = self.context.clone();
        let base = self.base.clone();
        self.registration = Some(Box::pin(async move {
            let device = context.device.as_ref().ok_or_else(ws::closed)?;
            let (token, _) = context.tokens.get(false).await?;
            register(&context.http, &base, &token, device).await
        }));
        Ok(())
    }

    async fn registered(&mut self, result: Result<String, Error>) -> Result<(), Error> {
        match result {
            Ok(webhook_id) => {
                self.context.webhook.replace(Some(webhook_id.clone()));
                (self.context.emit)(Event::Registered { webhook_id });
                self.open_push_channel().await
            }
            Err(_) => {
                self.retry_push_later();
                Ok(())
            }
        }
    }

    fn retry_push_later(&mut self) {
        self.push_failures += 1;
        if self.push_failures <= MAX_PUSH_FAILURES {
            let delay = Duration::from_secs(5) * 2u32.pow(self.push_failures);
            self.push_retry_at = Some(Instant::now() + delay);
        }
    }

    async fn notify(&mut self, event: Value) -> Result<(), Error> {
        if let Some(notification) = notification(&event) {
            (self.context.emit)(notification);
        }
        let webhook = self.context.webhook.borrow().clone();
        if let (Some(confirm_id), Some(webhook)) = (event["hass_confirm_id"].as_str(), webhook) {
            let message = json!({
                "type": "mobile_app/push_notification_confirm",
                "webhook_id": webhook,
                "confirm_id": confirm_id,
            });
            self.request(message, Some(Pending::PushConfirm)).await?;
        }
        Ok(())
    }
}

async fn at(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

/// `None` for the commands that only make sense to the mobile apps.
fn notification(event: &Value) -> Option<Event> {
    let message = match &event["message"] {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    };
    let is_command = message.starts_with("command_")
        || matches!(
            message.as_str(),
            "clear_notification"
                | "clear_badge"
                | "delete_alert"
                | "remove_channel"
                | "request_location_update"
                | "request_location_updates"
                | "update_complications"
                | "update_widgets"
        );
    if is_command {
        return None;
    }
    let title = event["title"].as_str().filter(|title| !title.is_empty());
    if message.is_empty() && title.is_none() {
        return None;
    }
    let data = &event["data"];
    let click_url = data["clickAction"].as_str().or(data["url"].as_str());
    Some(Event::Notification {
        title: title.map(str::to_owned),
        message,
        click_url: click_url.map(str::to_owned),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_stays_in_range() {
        for failures in 0..40 {
            let delay = backoff(failures).as_secs_f32();
            assert!((1.0..=MAX_BACKOFF).contains(&delay), "{failures}: {delay}");
        }
        assert!(backoff(0).as_secs_f32() < 1.3);
        assert!(backoff(10).as_secs_f32() > 48.0);
    }

    #[test]
    fn parses_notifications() {
        let event = json!({
            "message": "Hi",
            "title": "T",
            "data": {"url": "/b", "clickAction": "/a"},
        });
        let Some(Event::Notification {
            title,
            message,
            click_url,
        }) = notification(&event)
        else {
            panic!()
        };
        assert_eq!(title.as_deref(), Some("T"));
        assert_eq!(message, "Hi");
        assert_eq!(click_url.as_deref(), Some("/a"));

        assert!(notification(&json!({"message": "clear_notification"})).is_none());
        assert!(notification(&json!({"message": "command_screen_on"})).is_none());
        assert!(notification(&json!({})).is_none());
    }

    #[test]
    fn replies_exactly_once() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let other = sender.clone();
        drop(Reply::<u8>::new(move |result| sender.send(result).unwrap()));
        Reply::new(move |result| other.send(result).unwrap()).send(Ok(1u8));
        let results: Vec<_> = receiver.iter().collect();
        assert_eq!(results, [Err(ws::closed()), Ok(1)]);
    }

    #[test]
    fn cleans_favorites() {
        let favorites = ["light.a", "bad", "light.a", "switch.b"].map(str::to_owned);
        assert_eq!(clean(favorites.into()), ["light.a", "switch.b"]);
    }
}
