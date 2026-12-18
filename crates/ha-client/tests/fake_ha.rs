//! Behaviour against an in-process fake Home Assistant.

mod support;

use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use ha_client::{Device, Entity, Error, Event, exchange_code, probe, revoke};
use serde_json::json;
use support::{Client, FakeHa, REFRESH_TOKEN, WAIT, eventually, options};
use url::Url;

fn device(webhook_id: Option<&str>) -> Option<Device> {
    Some(Device {
        device_id: "device-1".into(),
        device_name: "Test PC".into(),
        app_version: "0.1.0".into(),
        os_version: "11".into(),
        webhook_id: webhook_id.map(str::to_owned),
    })
}

/// An address that refuses connections.
fn closed_url() -> Url {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    Url::parse(&format!("http://127.0.0.1:{port}/")).unwrap()
}

fn token(client: &Client, force: bool) -> Result<(String, u64), Error> {
    let (sender, receiver) = channel();
    client
        .session
        .access_token(force, move |result| sender.send(result).unwrap());
    receiver.recv_timeout(WAIT).unwrap()
}

fn is_signed_out(event: &Event) -> Option<()> {
    matches!(event, Event::SignedOut).then_some(())
}

fn disconnected(event: &Event) -> Option<Error> {
    match event {
        Event::Disconnected { reason } => Some(reason.clone()),
        Event::SignedOut => panic!("signed out"),
        _ => None,
    }
}

fn states(event: &Event) -> Option<Vec<Entity>> {
    match event {
        Event::States(states) => Some(states.clone()),
        _ => None,
    }
}

#[test]
fn signs_in() {
    let ha = FakeHa::start();
    assert_eq!(probe(&ha.url), Ok(()));
    assert_eq!(
        exchange_code(&ha.url, "good-code").as_deref(),
        Ok(REFRESH_TOKEN)
    );
    assert_eq!(exchange_code(&ha.url, "bad-code"), Err(Error::Auth));
    assert_eq!(revoke(&ha.url, REFRESH_TOKEN), Ok(()));

    let client = Client::start(options(&[&ha.url]));
    client.wait("Connecting", |event| {
        matches!(event, Event::Connecting).then_some(())
    });
    assert_eq!(client.connected(), ha.url);
}

#[test]
fn tells_failures_apart() {
    assert!(matches!(probe(&closed_url()), Err(Error::Network(_))));
    let ha = FakeHa::start();
    ha.state().token_error = Some((502, json!({})));
    assert!(matches!(
        exchange_code(&ha.url, "good-code"),
        Err(Error::Protocol(_))
    ));
}

#[test]
fn never_follows_redirects() {
    let ha = FakeHa::start();
    let other = FakeHa::start();
    ha.state().redirect = Some(other.url.as_str().trim_end_matches('/').into());
    assert_eq!(probe(&ha.url), Err(Error::NotHomeAssistant));
    assert!(exchange_code(&ha.url, "good-code").is_err());
    let client = Client::start(options(&[&ha.url]));
    client.wait("Disconnected", disconnected);
    assert!(other.state().token_requests.is_empty());
}

#[test]
fn rejected_refresh_signs_out() {
    let ha = FakeHa::start();
    ha.state().token_error = Some((400, json!({"error": "invalid_grant"})));
    let client = Client::start(options(&[&ha.url]));
    client.wait("SignedOut", is_signed_out);
    assert_eq!(token(&client, false), Err(Error::Auth));
    assert!(client.during(Duration::from_millis(1500)).is_empty());
    assert_eq!(ha.state().token_requests.len(), 1);
}

#[test]
fn revoked_while_connected_signs_out() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    ha.state().access_tokens.clear();
    ha.state().token_error = Some((400, json!({"error": "invalid_grant"})));
    ha.kick();
    client.wait("SignedOut", is_signed_out);

    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    ha.state().token_error = Some((400, json!({"error": "invalid_grant"})));
    assert_eq!(token(&client, true), Err(Error::Auth));
    client.wait("SignedOut", is_signed_out);
}

/// Away from home, another server may answer at the local address.
#[test]
fn one_rejection_does_not_sign_out_while_the_other_url_is_down() {
    let stranger = FakeHa::start();
    stranger.state().token_error = Some((400, json!({"error": "invalid_grant"})));
    let own = FakeHa::start();
    own.state().offline = true;
    let client = Client::start(options(&[&stranger.url, &own.url]));
    assert_eq!(client.wait("Disconnected", disconnected), Error::Auth);
    own.state().offline = false;
    client.connected();
}

#[test]
fn other_errors_do_not_sign_out() {
    for (status, body) in [
        (400, json!("400: Bad Request")),
        (403, json!("403: Forbidden")),
        (403, json!({"error": "access_denied"})),
        (500, json!({})),
    ] {
        let ha = FakeHa::start();
        ha.state().token_error = Some((status, body));
        let client = Client::start(options(&[&ha.url]));
        client.wait("Disconnected", disconnected);
        ha.state().token_error = None;
        client.connected();
    }
}

#[test]
fn reconnects_after_network_loss() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    ha.state().offline = true;
    ha.kick();
    for _ in 0..2 {
        let reason = client.wait("Disconnected", disconnected);
        assert!(matches!(reason, Error::Network(_)), "{reason:?}");
    }
    assert!(matches!(token(&client, true), Err(Error::Network(_))));
    ha.state().offline = false;
    client.connected();
}

#[test]
fn expired_access_token_is_renewed() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    ha.state().access_tokens.clear();
    ha.kick();
    client.wait("Disconnected", disconnected);
    client.connected();
    assert_eq!(ha.state().token_requests.len(), 2);
}

#[test]
fn falls_back_to_second_url_and_returns() {
    let ha = FakeHa::start();
    let dead = closed_url();
    let client = Client::start(options(&[&dead, &ha.url]));
    assert_eq!(client.connected(), ha.url);

    let internal = FakeHa::start();
    let external = FakeHa::start();
    internal.state().offline = true;
    let client = Client::start(options(&[&internal.url, &external.url]));
    assert_eq!(client.connected(), external.url);
    // Both are the same Home Assistant, so they share tokens.
    internal.state().access_tokens = external.state().access_tokens.clone();
    internal.state().offline = false;
    client.session.reconnect();
    assert_eq!(client.connected(), internal.url);
}

#[test]
fn reconnect_skips_the_backoff() {
    let ha = FakeHa::start();
    ha.state().offline = true;
    let client = Client::start(options(&[&ha.url]));
    for _ in 0..3 {
        client.wait("Disconnected", disconnected);
    }
    // The next attempt would be more than 3 seconds away.
    ha.state().offline = false;
    let asked_at = Instant::now();
    client.session.reconnect();
    client.connected();
    assert!(asked_at.elapsed() < Duration::from_secs(2));
}

#[test]
fn follows_favorites() {
    let ha = FakeHa::start();
    let mut options = options(&[&ha.url]);
    options.favorites = ["sensor.power", "light.lamp", "Not valid", "light.missing"]
        .map(str::to_owned)
        .into();
    let client = Client::start(options);
    let first = client.wait("States", states);
    let ids: Vec<_> = first.iter().map(|e| e.entity_id.as_str()).collect();
    assert_eq!(ids, ["sensor.power", "light.lamp"]);
    assert_eq!(first[0].unit.as_deref(), Some("W"));
    assert_eq!(first[1].name, "Lamp");

    // A burst becomes one event.
    ha.set_state("light.lamp", "on");
    ha.set_state("light.lamp", "off");
    ha.set_state("light.lamp", "on");
    let events = client.during(Duration::from_millis(600));
    let changes: Vec<_> = events.iter().filter_map(states).collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0][1].state, "on");

    client.session.set_favorites(vec!["lock.door".into()]);
    let changed = client.wait("States", states);
    assert_eq!(changed.len(), 1);
    assert_eq!(changed[0].state, "locked");

    client.session.set_favorites(vec![]);
    assert!(client.wait("States", states).is_empty());
    let subscriptions = ha.commands("subscribe_entities");
    assert_eq!(subscriptions.len(), 2);
    eventually("unsubscribed", || {
        ha.commands("unsubscribe_events").len() == 2
    });
}

#[test]
fn activates_entities() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    for id in ["light.lamp", "lock.door", "sensor.power"] {
        client.session.activate(id.into());
    }
    eventually("two calls", || ha.commands("call_service").len() == 2);
    let calls = ha.commands("call_service");
    let call = |index: usize| {
        let call = &calls[index];
        (
            call["domain"].as_str().unwrap().to_owned(),
            call["service"].as_str().unwrap().to_owned(),
            call["target"]["entity_id"].as_str().unwrap().to_owned(),
        )
    };
    let expected = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(call(0), expected("homeassistant", "toggle", "light.lamp"));
    // Not a favourite, so its state had to be asked for.
    assert_eq!(call(1), expected("lock", "unlock", "lock.door"));
}

#[test]
fn lists_entities() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    let list = || {
        let (sender, receiver) = channel();
        client
            .session
            .list_entities(move |result| sender.send(result).unwrap());
        receiver.recv_timeout(WAIT).unwrap()
    };
    let names: Vec<_> = list().unwrap().into_iter().map(|e| e.name).collect();
    assert_eq!(names, ["Door", "Lamp", "Power"]);

    ha.state().offline = true;
    ha.kick();
    client.wait("Disconnected", disconnected);
    assert!(matches!(list(), Err(Error::Network(_))));
}

#[test]
fn receives_and_confirms_notifications() {
    let ha = FakeHa::start();
    let mut options = options(&[&ha.url]);
    options.device = device(None);
    let client = Client::start(options);
    let webhook = client.wait("Registered", |event| match event {
        Event::Registered { webhook_id } => Some(webhook_id.clone()),
        _ => None,
    });
    assert_eq!(webhook, "hook-1");
    let registration = ha.state().registrations[0].clone();
    assert_eq!(registration["app_id"], "home_rust");
    assert_eq!(registration["app_data"]["push_websocket_channel"], true);

    let channels = || ha.commands("mobile_app/push_notification_channel");
    eventually("push channel", || channels().len() == 1);
    assert_eq!(channels()[0]["support_confirm"], true);
    ha.notify(json!({
        "title": "Door",
        "message": "Open",
        "data": {"url": "/lovelace/door"},
        "hass_confirm_id": "c1",
    }));
    let notification = |event: &Event| match event {
        Event::Notification {
            title,
            message,
            click_url,
        } => Some((title.clone(), message.clone(), click_url.clone())),
        _ => None,
    };
    assert_eq!(
        client.wait("Notification", notification),
        (
            Some("Door".into()),
            "Open".into(),
            Some("/lovelace/door".into())
        )
    );
    let confirmations = || ha.commands("mobile_app/push_notification_confirm");
    eventually("confirmation", || confirmations().len() == 1);
    assert_eq!(confirmations()[0]["confirm_id"], "c1");
    assert_eq!(confirmations()[0]["webhook_id"], "hook-1");

    // A late confirmation closes the channel on the server; it must reopen.
    ha.notify(json!({"message": "Late", "hass_confirm_id": "late"}));
    client.wait("Notification", notification);
    eventually("reopened channel", || channels().len() == 2);
    ha.notify(json!({"message": "Again", "hass_confirm_id": "c2"}));
    assert_eq!(client.wait("Notification", notification).1, "Again");

    // Reconnecting keeps the registration.
    client.session.reconnect();
    client.connected();
    eventually("channel after reconnect", || channels().len() == 3);
    assert_eq!(ha.state().registrations.len(), 1);
}

#[test]
fn registers_again_when_the_webhook_is_stale() {
    let ha = FakeHa::start();
    let mut options = options(&[&ha.url]);
    options.device = device(Some("stale"));
    let client = Client::start(options);
    client.wait("Registered", |event| {
        matches!(event, Event::Registered { .. }).then_some(())
    });
    let channels = || ha.commands("mobile_app/push_notification_channel");
    eventually("new channel", || channels().len() == 2);
    assert_eq!(channels()[0]["webhook_id"], "stale");
    assert_eq!(channels()[1]["webhook_id"], "hook-1");
    assert_eq!(ha.state().registrations.len(), 1);
}

#[test]
fn keeps_the_webhook_while_home_assistant_starts() {
    let ha = FakeHa::start();
    ha.state().core_state = "STARTING";
    let mut options = options(&[&ha.url]);
    options.device = device(Some("known"));
    let client = Client::start(options);
    client.connected();
    eventually("state check", || !ha.commands("get_config").is_empty());
    let events = client.during(Duration::from_millis(500));
    let registered = events
        .iter()
        .any(|event| matches!(event, Event::Registered { .. }));
    assert!(!registered);
    assert!(ha.state().registrations.is_empty());
}

#[test]
fn access_tokens_are_cached_and_single_flight() {
    let ha = FakeHa::start();
    ha.state().token_delay = Duration::from_millis(300);
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    let (cached, seconds) = token(&client, false).unwrap();
    assert_eq!(cached, "access-1");
    assert!((1790..=1800).contains(&seconds));
    assert_eq!(ha.state().token_requests.len(), 1);

    let (sender, receiver) = channel();
    for _ in 0..5 {
        let sender = sender.clone();
        client
            .session
            .access_token(true, move |result| sender.send(result).unwrap());
    }
    drop(sender);
    let tokens: Vec<_> = receiver.iter().map(|result| result.unwrap().0).collect();
    assert_eq!(tokens, ["access-2"; 5]);
    assert_eq!(ha.state().token_requests.len(), 2);
}

#[test]
fn drop_is_prompt_and_answers_replies() {
    let ha = FakeHa::start();
    let client = Client::start(options(&[&ha.url]));
    client.connected();
    ha.state().token_delay = Duration::from_secs(8);
    let (sender, receiver) = channel();
    client
        .session
        .access_token(true, move |result| sender.send(result).unwrap());
    eventually("refresh", || ha.state().token_requests.len() == 2);
    let dropped_at = Instant::now();
    drop(client.session);
    assert!(dropped_at.elapsed() < Duration::from_millis(400));
    let reply = receiver.recv_timeout(Duration::from_secs(1)).unwrap();
    assert!(matches!(reply, Err(Error::Network(_))));
}
