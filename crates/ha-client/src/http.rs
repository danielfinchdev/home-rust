use std::time::Duration;

use reqwest::{Client, Response, StatusCode, redirect};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use url::Url;

use crate::urls::endpoint;
use crate::{CLIENT_ID, Device, Error};

pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
const PROBE_TIMEOUT: Duration = Duration::from_secs(8);
const MAX_BODY: usize = 256 * 1024;

/// Why `/auth/token` did not return a token.
#[derive(Debug)]
pub(crate) enum TokenError {
    /// The refresh token or code is not valid.
    Rejected,
    /// Valid, but the user may not sign in from here (for example, a
    /// local-only user through the external URL).
    Denied,
    Other(Error),
}

impl From<TokenError> for Error {
    fn from(error: TokenError) -> Self {
        match error {
            TokenError::Rejected | TokenError::Denied => Error::Auth,
            TokenError::Other(error) => error,
        }
    }
}

#[derive(Deserialize)]
pub(crate) struct TokenResponse {
    pub access_token: String,
    pub expires_in: u64,
    pub refresh_token: Option<String>,
}

pub(crate) fn client() -> Result<Client, Error> {
    Client::builder()
        // Tokens must never follow a redirect to another origin.
        .redirect(redirect::Policy::none())
        .no_proxy()
        .connect_timeout(CONNECT_TIMEOUT)
        .timeout(REQUEST_TIMEOUT)
        .pool_max_idle_per_host(0)
        .build()
        .map_err(network)
}

pub(crate) fn network(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        return Error::Network("timed out".into());
    }
    Error::Network(root_cause(&error.without_url()))
}

/// The innermost cause is the useful part ("connection refused", ...).
pub(crate) fn root_cause(error: &dyn std::error::Error) -> String {
    let mut error = error;
    while let Some(source) = error.source() {
        error = source;
    }
    error.to_string()
}

async fn read_json<T: DeserializeOwned>(mut response: Response) -> Result<T, Error> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(network)? {
        if body.len() + chunk.len() > MAX_BODY {
            return Err(Error::Protocol("response too large".into()));
        }
        body.extend_from_slice(&chunk);
    }
    // serde_json errors can quote the input, which may hold a token.
    serde_json::from_slice(&body).map_err(|_| Error::Protocol("invalid JSON".into()))
}

fn bad_status(status: StatusCode) -> Error {
    Error::Protocol(format!("HTTP {}", status.as_u16()))
}

pub(crate) async fn token_request(
    http: &Client,
    base: &Url,
    grant: [(&str, &str); 2],
) -> Result<TokenResponse, TokenError> {
    let [kind, secret] = grant;
    let response = http
        .post(endpoint(base, "/auth/token"))
        .form(&[kind, secret, ("client_id", CLIENT_ID)])
        .send()
        .await
        .map_err(|error| TokenError::Other(network(error)))?;
    let status = response.status();
    match status.as_u16() {
        200 => read_json(response).await.map_err(TokenError::Other),
        // Reverse proxies and IP bans use these codes too. Only an OAuth error
        // body says something about the token itself.
        400 | 401 | 403 => {
            let body: Value = read_json(response).await.unwrap_or_default();
            Err(match body["error"].as_str() {
                Some("invalid_grant" | "invalid_request") => TokenError::Rejected,
                Some("access_denied") => TokenError::Denied,
                _ => TokenError::Other(bad_status(status)),
            })
        }
        _ => Err(TokenError::Other(bad_status(status))),
    }
}

pub(crate) async fn register(
    http: &Client,
    base: &Url,
    access_token: &str,
    device: &Device,
) -> Result<String, Error> {
    let os_name = if cfg!(windows) {
        "Windows"
    } else {
        std::env::consts::OS
    };
    let response = http
        .post(endpoint(base, "/api/mobile_app/registrations"))
        .bearer_auth(access_token)
        .json(&json!({
            "app_id": "home_rust",
            "app_name": "home-rust",
            "app_version": device.app_version,
            "device_id": device.device_id,
            "device_name": device.device_name,
            "manufacturer": "home-rust",
            "model": "Desktop",
            "os_name": os_name,
            "os_version": device.os_version,
            "supports_encryption": false,
            "app_data": { "push_websocket_channel": true },
        }))
        .send()
        .await
        .map_err(network)?;
    if !response.status().is_success() {
        return Err(bad_status(response.status()));
    }
    let body: Value = read_json(response).await?;
    match body["webhook_id"].as_str() {
        Some(id) if !id.is_empty() => Ok(id.to_owned()),
        _ => Err(Error::Protocol("registration without webhook id".into())),
    }
}

fn block_on<T>(work: impl AsyncFnOnce(Client) -> Result<T, Error>) -> Result<T, Error> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| Error::Network(error.to_string()))?;
    let result = runtime.block_on(async { work(client()?).await });
    // A slow DNS lookup must not hold the caller back.
    runtime.shutdown_background();
    result
}

/// Checks that `base` answers like Home Assistant. Blocking.
pub fn probe(base: &Url) -> Result<(), Error> {
    block_on(async |http| {
        let response = http
            .get(endpoint(base, "/auth/providers"))
            .timeout(PROBE_TIMEOUT)
            .send()
            .await
            .map_err(network)?;
        let status = response.status().as_u16();
        let body: Value = match read_json(response).await {
            Ok(body) => body,
            Err(error @ Error::Network(_)) => return Err(error),
            Err(_) => return Err(Error::NotHomeAssistant),
        };
        // Old versions return the bare list.
        let providers = body.get("providers").unwrap_or(&body).as_array();
        let is_ha = match status {
            200 => providers.is_some_and(|list| list.iter().all(|p| p["type"].is_string())),
            400 => body["code"] == "onboarding_required",
            _ => false,
        };
        if is_ha {
            Ok(())
        } else {
            Err(Error::NotHomeAssistant)
        }
    })
}

/// Trades the authorization code for a refresh token. Blocking.
pub fn exchange_code(base: &Url, code: &str) -> Result<String, Error> {
    block_on(async |http| {
        let grant = [("grant_type", "authorization_code"), ("code", code)];
        token_request(&http, base, grant)
            .await?
            .refresh_token
            .ok_or_else(|| Error::Protocol("no refresh token".into()))
    })
}

/// Revokes the refresh token and every access token made from it. Blocking.
pub fn revoke(base: &Url, refresh_token: &str) -> Result<(), Error> {
    block_on(async |http| {
        let response = http
            .post(endpoint(base, "/auth/revoke"))
            .form(&[("token", refresh_token)])
            .send()
            .await
            .map_err(network)?;
        if response.status().is_success() {
            Ok(())
        } else {
            Err(bad_status(response.status()))
        }
    })
}
