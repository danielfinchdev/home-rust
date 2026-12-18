//! A small Home Assistant client: discovery, OAuth2 sign-in, and a long-lived
//! websocket session that reports favourite entities and notifications.

mod discovery;
mod entities;
mod http;
mod session;
mod tokens;
mod urls;
mod ws;

use std::fmt;

use serde::Serialize;
use url::Url;

pub use discovery::discover;
pub use http::{exchange_code, probe, revoke};
pub use session::Session;
pub use urls::{authorize_url, normalize_url, parse_callback};

pub const CLIENT_ID: &str = "http://home-rust.localhost/";
pub const REDIRECT_URI: &str = "http://home-rust.localhost/callback";

/// Messages never contain tokens, codes or webhook ids.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    InvalidUrl,
    Network(String),
    NotHomeAssistant,
    /// Home Assistant refused the token or code.
    Auth,
    Protocol(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::InvalidUrl => f.write_str("invalid address"),
            Error::Network(message) => write!(f, "network error: {message}"),
            Error::NotHomeAssistant => f.write_str("this address is not a Home Assistant server"),
            Error::Auth => f.write_str("Home Assistant rejected the sign-in"),
            Error::Protocol(message) => write!(f, "unexpected response: {message}"),
        }
    }
}

impl std::error::Error for Error {}

/// A Home Assistant instance found on the local network.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub name: String,
    pub url: String,
    pub internal_url: Option<String>,
    pub external_url: Option<String>,
    pub version: Option<String>,
}

#[derive(Clone)]
pub struct Options {
    /// In order of preference: internal, then external.
    pub urls: Vec<Url>,
    pub refresh_token: String,
    pub favorites: Vec<String>,
    /// `Some` turns native notifications on.
    pub device: Option<Device>,
}

#[derive(Clone)]
pub struct Device {
    pub device_id: String,
    pub device_name: String,
    pub app_version: String,
    pub os_version: String,
    pub webhook_id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entity {
    pub entity_id: String,
    pub name: String,
    pub state: String,
    pub unit: Option<String>,
}

#[derive(Clone)]
pub enum Event {
    Connecting,
    Connected {
        base: Url,
        ha_version: String,
    },
    Disconnected {
        reason: Error,
    },
    /// The refresh token was rejected; the session no longer retries.
    SignedOut,
    /// A new webhook id that the app must persist.
    Registered {
        webhook_id: String,
    },
    /// Favourites known to Home Assistant, in the order they were configured.
    States(Vec<Entity>),
    Notification {
        title: Option<String>,
        message: String,
        click_url: Option<String>,
    },
}

const REDACTED: &str = "[redacted]";

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let urls: Vec<_> = self.urls.iter().map(Url::as_str).collect();
        f.debug_struct("Options")
            .field("urls", &urls)
            .field("refresh_token", &REDACTED)
            .field("favorites", &self.favorites)
            .field("device", &self.device)
            .finish()
    }
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("device_name", &self.device_name)
            .field("app_version", &self.app_version)
            .field("os_version", &self.os_version)
            .field("webhook_id", &self.webhook_id.as_ref().map(|_| REDACTED))
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Connecting => f.write_str("Connecting"),
            Event::Connected { base, ha_version } => f
                .debug_struct("Connected")
                .field("base", &base.as_str())
                .field("ha_version", ha_version)
                .finish(),
            Event::Disconnected { reason } => f
                .debug_struct("Disconnected")
                .field("reason", reason)
                .finish(),
            Event::SignedOut => f.write_str("SignedOut"),
            Event::Registered { .. } => f
                .debug_struct("Registered")
                .field("webhook_id", &REDACTED)
                .finish(),
            Event::States(states) => f.debug_tuple("States").field(states).finish(),
            // Notifications can carry one-time codes and other private text.
            Event::Notification { .. } => f.debug_struct("Notification").finish_non_exhaustive(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_hides_secrets() {
        let options = Options {
            urls: vec![Url::parse("http://ha.test:8123/").unwrap()],
            refresh_token: "s3cret-refresh".into(),
            favorites: vec![],
            device: Some(Device {
                device_id: "s3cret-device".into(),
                device_name: "pc".into(),
                app_version: "1".into(),
                os_version: "11".into(),
                webhook_id: Some("s3cret-hook".into()),
            }),
        };
        let registered = Event::Registered {
            webhook_id: "s3cret-hook".into(),
        };
        let notification = Event::Notification {
            title: Some("s3cret".into()),
            message: "s3cret".into(),
            click_url: Some("s3cret".into()),
        };
        let text = format!("{options:?} {registered:?} {notification:?}");
        assert!(!text.contains("s3cret"), "{text}");
        assert!(text.contains("ha.test"));
    }
}
