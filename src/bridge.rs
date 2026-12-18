//! Messages between the web pages and the app.
//!
//! Every message carries the URL of the page that sent it. Only the bundled
//! settings page may run commands, and only the configured Home Assistant may
//! ask for an access token.

use std::borrow::Cow;

use serde_json::{Value, json};
use url::Url;
use wry::http::{Response, header};

pub const PAGE: &str = "http://home-rust.localhost/";
pub const PROTOCOL: &str = "home-rust";

/// Implements `window.externalApp`, the interface the Home Assistant frontend
/// offers to companion apps, so that signing in once is enough.
pub const INIT_SCRIPT: &str = r#"(() => {
  if (window.top !== window) return;
  const send = (message) => window.ipc.postMessage(JSON.stringify(message));
  window.addEventListener("keydown", (event) => {
    if (event.key === "F11" && !event.repeat) {
      event.preventDefault();
      send({ cmd: "fullscreen" });
    }
  }, true);
  if (location.hostname === "home-rust.localhost") return;
  const parse = (payload) => { try { return JSON.parse(payload) || {}; } catch { return {}; } };
  window.externalApp = {
    getExternalAuth: (payload) => send({ cmd: "auth", force: parse(payload).force === true }),
    revokeExternalAuth: () => send({ cmd: "revoke" }),
    externalBus: (payload) => {
      const message = parse(payload);
      if (message.type === "config/get") {
        setTimeout(() => window.externalBus({
          id: message.id, type: "result", success: true,
          result: { hasSettingsScreen: true },
        }));
      } else if (message.type === "config_screen/show") {
        send({ cmd: "settings" });
      }
    },
  };
})();"#;

#[derive(Debug, PartialEq)]
pub enum Request {
    // From either page
    Fullscreen,
    // From the Home Assistant frontend
    Auth { force: bool },
    Revoke,
    ShowSettings,
    // From the settings page
    Ready,
    Discover,
    Probe(String),
    Connect { internal: String, external: String },
    CancelConnect,
    Save(Value),
    ListEntities,
    SignOut,
    OpenHome,
    OpenRepo,
}

pub fn same_origin(a: &Url, b: &Url) -> bool {
    a.origin() == b.origin()
}

pub fn is_page(url: &Url) -> bool {
    Url::parse(PAGE).is_ok_and(|page| same_origin(&page, url))
}

/// Returns `None` for anything the sending page is not entitled to ask.
pub fn parse(source: &str, body: &str, home: &[Url]) -> Option<Request> {
    let source = Url::parse(source).ok()?;
    let message: Value = serde_json::from_str(body).ok()?;
    let command = message["cmd"].as_str()?;
    let text = |key: &str| message[key].as_str().unwrap_or_default().to_owned();

    if is_page(&source) {
        Some(match command {
            "fullscreen" => Request::Fullscreen,
            "ready" => Request::Ready,
            "discover" => Request::Discover,
            "probe" => Request::Probe(text("url")),
            "connect" => Request::Connect {
                internal: text("internal_url"),
                external: text("external_url"),
            },
            "cancel_connect" => Request::CancelConnect,
            "save" => Request::Save(message["settings"].clone()),
            "list_entities" => Request::ListEntities,
            "sign_out" => Request::SignOut,
            "open_home" => Request::OpenHome,
            "open_repo" => Request::OpenRepo,
            _ => return None,
        })
    } else if home.iter().any(|url| same_origin(url, &source)) {
        Some(match command {
            "fullscreen" => Request::Fullscreen,
            "auth" => Request::Auth {
                force: message["force"] == true,
            },
            "revoke" => Request::Revoke,
            "settings" => Request::ShowSettings,
            _ => return None,
        })
    } else {
        None
    }
}

/// Runs only if the page is still the one that should see the message: it may
/// have navigated away since it asked.
fn guarded(origin: &Url, call: &str) -> String {
    let origin = json!(origin.origin().ascii_serialization());
    format!("if (location.origin === {origin}) {{ {call} }}")
}

pub fn page_message(message: &Value) -> String {
    let page = Url::parse(PAGE).expect("constant URL");
    let call = format!("window.homeRust?.receive({})", script_json(message));
    guarded(&page, &call)
}

pub fn auth_reply(home: &Url, token: Option<(String, u64)>) -> String {
    let arguments = match token {
        Some((access_token, expires_in)) => {
            let data = json!({"access_token": access_token, "expires_in": expires_in});
            format!("true, {}", script_json(&data))
        }
        None => "false".into(),
    };
    guarded(home, &format!("window.externalAuthSetToken?.({arguments})"))
}

pub fn revoke_reply(home: &Url) -> String {
    guarded(home, "window.externalAuthRevokeToken?.(true)")
}

fn script_json(value: &Value) -> String {
    value.to_string().replace('<', "\\u003c")
}

pub fn serve(path: &str) -> Response<Cow<'static, [u8]>> {
    const HTML: &str = "text/html; charset=utf-8";
    const CSS: &str = "text/css; charset=utf-8";
    const JS: &str = "text/javascript; charset=utf-8";
    let (status, kind, body): (u16, &str, &'static [u8]) = match path {
        "/" | "/index.html" => (200, HTML, include_bytes!("../ui/index.html")),
        "/app.css" => (200, CSS, include_bytes!("../ui/app.css")),
        "/app.js" => (200, JS, include_bytes!("../ui/app.js")),
        "/icon.svg" => (200, "image/svg+xml", include_bytes!("../assets/icon.svg")),
        _ => (404, "text/plain", b""),
    };
    Response::builder()
        .status(status)
        .header(header::CONTENT_TYPE, kind)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .header(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; \
             base-uri 'none'; form-action 'none'; frame-ancestors 'none'",
        )
        .body(Cow::Borrowed(body))
        .expect("static response")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> Vec<Url> {
        vec![Url::parse("http://ha.local:8123/").unwrap()]
    }

    #[test]
    fn only_home_assistant_may_ask_for_a_token() {
        let auth = r#"{"cmd":"auth","force":true}"#;
        assert_eq!(
            parse("http://ha.local:8123/lovelace", auth, &home()),
            Some(Request::Auth { force: true })
        );
        for other in [
            "http://ha.local/",
            "https://ha.local:8123/",
            "http://evil.example/",
            "http://ha.local:8123@evil.example/",
            "about:blank",
            PAGE,
        ] {
            assert_eq!(parse(other, auth, &home()), None, "{other}");
        }
    }

    #[test]
    fn only_the_settings_page_may_run_commands() {
        let save = r#"{"cmd":"save","settings":{"hotkey":""}}"#;
        assert!(parse(PAGE, save, &home()).is_some());
        assert!(parse("http://ha.local:8123/", save, &home()).is_none());
        assert!(parse("http://home-rust.evil.example/", save, &home()).is_none());
    }

    #[test]
    fn replies_are_bound_to_the_origin() {
        let script = auth_reply(&home()[0], Some(("tok".into(), 1800)));
        assert!(script.starts_with(r#"if (location.origin === "http://ha.local:8123")"#));
        assert!(page_message(&json!({"name": "</script>"})).contains("\\u003c/script>"));
    }
}
