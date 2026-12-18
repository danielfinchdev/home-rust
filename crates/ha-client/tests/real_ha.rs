//! Runs against a fresh, throwaway Home Assistant, which it onboards itself:
//!
//! ```sh
//! docker run -d -p 8123:8123 ghcr.io/home-assistant/home-assistant:stable
//! HA_TEST_URL=http://127.0.0.1:8123 cargo test -p ha-client -- --include-ignored
//! ```

use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use ha_client::{
    CLIENT_ID, Device, Error, Event, Options, REDIRECT_URI, Session, authorize_url, exchange_code,
    normalize_url, probe, revoke,
};
use reqwest::Client;
use serde_json::{Value, json};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::Message;
use url::Url;

const STARTUP: Duration = Duration::from_secs(300);
const WAIT: Duration = Duration::from_secs(60);

fn block_on<T>(work: impl Future<Output = T>) -> T {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(work)
}

async fn post(http: &Client, url: Url, token: Option<&str>, body: Value) -> Value {
    let path = url.path().to_owned();
    let mut request = http.post(url).json(&body);
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request.send().await.unwrap();
    let status = response.status();
    assert!(status.is_success(), "{path}: HTTP {status}");
    response.json().await.unwrap()
}

async fn wait_until_up(http: &Client, base: &Url) {
    let deadline = Instant::now() + STARTUP;
    let url = base.join("/api/onboarding").unwrap();
    loop {
        if let Ok(response) = http.get(url.clone()).send().await
            && response.status().is_success()
        {
            let steps: Value = response.json().await.unwrap();
            let is_fresh = steps
                .as_array()
                .unwrap()
                .iter()
                .all(|step| step["done"] == false);
            assert!(is_fresh, "HA_TEST_URL must be a fresh installation");
            return;
        }
        assert!(Instant::now() < deadline, "Home Assistant did not start");
        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

async fn onboard(http: &Client, base: &Url, username: &str, password: &str) {
    let url = |path: &str| base.join(path).unwrap();
    let user = json!({
        "name": "Test",
        "username": username,
        "password": password,
        "client_id": CLIENT_ID,
        "language": "en",
    });
    let reply = post(http, url("/api/onboarding/users"), None, user).await;
    let form = [
        ("grant_type", "authorization_code"),
        ("code", reply["auth_code"].as_str().unwrap()),
        ("client_id", CLIENT_ID),
    ];
    let request = http.post(url("/auth/token")).form(&form);
    let tokens: Value = request.send().await.unwrap().json().await.unwrap();
    let token = tokens["access_token"].as_str();
    for step in ["core_config", "analytics"] {
        let url = url(&format!("/api/onboarding/{step}"));
        post(http, url, token, json!({})).await;
    }
    let body = json!({"client_id": CLIENT_ID, "redirect_uri": REDIRECT_URI});
    post(http, url("/api/onboarding/integration"), token, body).await;
}

/// What the login page does in the browser.
async fn log_in(http: &Client, base: &Url, username: &str, password: &str) -> String {
    let page = http.get(authorize_url(base, "state")).send().await.unwrap();
    assert!(page.status().is_success());
    let flow = json!({
        "client_id": CLIENT_ID,
        "handler": ["homeassistant", null],
        "redirect_uri": REDIRECT_URI,
    });
    let url = base.join("/auth/login_flow").unwrap();
    let flow = post(http, url, None, flow).await;
    let path = format!("/auth/login_flow/{}", flow["flow_id"].as_str().unwrap());
    let login = json!({"client_id": CLIENT_ID, "username": username, "password": password});
    let done = post(http, base.join(&path).unwrap(), None, login).await;
    assert_eq!(done["type"], "create_entry");
    done["result"].as_str().unwrap().to_owned()
}

async fn create_input_boolean(base: &Url, token: &str, name: &str) {
    let mut url = base.join("/api/websocket").unwrap();
    let scheme = url.scheme().replace("http", "ws");
    url.set_scheme(&scheme).unwrap();
    let (mut socket, _) = connect_async(url.as_str()).await.unwrap();
    for message in [
        json!({"type": "auth", "access_token": token}),
        json!({"id": 1, "type": "input_boolean/create", "name": name}),
    ] {
        let message = Message::text(message.to_string());
        socket.send(message).await.unwrap();
    }
    while let Some(Ok(message)) = socket.next().await {
        let Ok(message) = serde_json::from_str::<Value>(message.to_text().unwrap()) else {
            continue;
        };
        if message["id"] == 1 {
            assert_eq!(message["success"], true, "{}", message["error"]);
            return;
        }
    }
    panic!("connection closed");
}

fn wait<T>(events: &Receiver<Event>, what: &str, pick: impl Fn(Event) -> Option<T>) -> T {
    let deadline = Instant::now() + WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = events.recv_timeout(left);
        let event = event.unwrap_or_else(|_| panic!("no {what}"));
        if let Some(found) = pick(event) {
            return found;
        }
    }
}

fn wait_for_state(events: &Receiver<Event>, expected: &str) {
    wait(events, expected, |event| match event {
        Event::States(states) => states
            .iter()
            .any(|e| e.name == "Test lamp" && e.state == expected)
            .then_some(()),
        _ => None,
    });
}

#[test]
#[ignore = "needs a fresh Home Assistant at HA_TEST_URL"]
fn works_with_home_assistant() {
    let base = std::env::var("HA_TEST_URL").expect("HA_TEST_URL is not set");
    let base = normalize_url(&base).unwrap();
    // Each `block_on` has its own runtime, so connections cannot be reused.
    let http = Client::builder().pool_max_idle_per_host(0).build().unwrap();
    let username = "tester";
    let password: String = std::iter::repeat_with(fastrand::alphanumeric)
        .take(24)
        .collect();

    let code = block_on(async {
        wait_until_up(&http, &base).await;
        onboard(&http, &base, username, &password).await;
        log_in(&http, &base, username, &password).await
    });
    assert_eq!(probe(&base), Ok(()));
    assert_eq!(exchange_code(&base, "wrong"), Err(Error::Auth));
    let refresh_token = exchange_code(&base, &code).unwrap();

    let (sender, events) = channel();
    let options = Options {
        urls: vec![base.clone()],
        refresh_token: refresh_token.clone(),
        favorites: vec!["input_boolean.test_lamp".into()],
        device: Some(Device {
            device_id: "home-rust-test".into(),
            device_name: "HR Test".into(),
            app_version: "0.0.0".into(),
            os_version: "0".into(),
            // Unknown to this installation, so the client has to register.
            webhook_id: Some("stale".into()),
        }),
    };
    let session = Session::start(options, move |event| {
        let _ = sender.send(event);
    });
    let version = wait(&events, "Connected", |event| match event {
        Event::Connected { ha_version, .. } => Some(ha_version),
        Event::SignedOut => panic!("signed out"),
        _ => None,
    });
    println!("connected to Home Assistant {version}");

    let (sender, receiver) = channel();
    session.access_token(false, move |result| sender.send(result).unwrap());
    let (token, seconds) = receiver.recv_timeout(WAIT).unwrap().unwrap();
    assert!(seconds > 60);

    // A favourite that appears, changes, and is listed.
    block_on(create_input_boolean(&base, &token, "Test lamp"));
    wait_for_state(&events, "off");
    session.activate("input_boolean.test_lamp".into());
    wait_for_state(&events, "on");
    let (sender, receiver) = channel();
    session.list_entities(move |result| sender.send(result).unwrap());
    let entities = receiver.recv_timeout(WAIT).unwrap().unwrap();
    assert!(
        entities
            .iter()
            .any(|e| e.entity_id == "input_boolean.test_lamp" && e.state == "on")
    );

    // The notify action only succeeds while the push channel is open.
    let url = base
        .join("/api/services/notify/mobile_app_hr_test")
        .unwrap();
    let body = json!({"title": "Hello", "message": "World", "data": {"url": "/energy"}});
    let deadline = Instant::now() + WAIT * 2;
    loop {
        let request = http.post(url.clone()).bearer_auth(&token).json(&body);
        let status = block_on(request.send()).unwrap().status();
        if status.is_success() {
            break;
        }
        assert!(Instant::now() < deadline, "notify: HTTP {status}");
        std::thread::sleep(Duration::from_secs(1));
    }
    let notification = wait(&events, "Notification", |event| match event {
        Event::Notification {
            title,
            message,
            click_url,
        } => Some((title, message, click_url)),
        _ => None,
    });
    let expected = (Some("Hello".into()), "World".into(), Some("/energy".into()));
    assert_eq!(notification, expected);

    assert_eq!(revoke(&base, &refresh_token), Ok(()));
    wait(&events, "SignedOut", |event| {
        matches!(event, Event::SignedOut).then_some(())
    });
}
