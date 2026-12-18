use std::cell::{Cell, RefCell};

use reqwest::Client;
use tokio::sync::{Mutex, Notify};
use tokio::time::{Duration, Instant};
use url::Url;

use crate::Error;
use crate::http::{TokenError, token_request};

/// Renew this long before expiry, so a token handed out is usable for a while.
const MARGIN: Duration = Duration::from_secs(120);

struct Cached {
    token: String,
    renew_at: Instant,
    expires_at: Instant,
}

/// Access tokens for one refresh token. At most one refresh runs at a time.
pub(crate) struct Tokens {
    http: Client,
    urls: Vec<Url>,
    refresh_token: String,
    /// The URL of the live connection, known to work.
    pub current: RefCell<Option<Url>>,
    cache: Mutex<Option<Cached>>,
    /// Counts finished refreshes, so queued callers can share the last result.
    generation: Cell<u64>,
    last_error: RefCell<Option<Error>>,
    rejected: Cell<bool>,
    pub rejected_signal: Notify,
}

impl Tokens {
    pub fn new(http: Client, urls: Vec<Url>, refresh_token: String) -> Self {
        Self {
            http,
            urls,
            refresh_token,
            current: RefCell::default(),
            cache: Mutex::default(),
            generation: Cell::new(0),
            last_error: RefCell::default(),
            rejected: Cell::new(false),
            rejected_signal: Notify::new(),
        }
    }

    /// Returns a token and the seconds it has left, through whichever URL works.
    pub async fn get(&self, force: bool) -> Result<(String, u64), Error> {
        let seen = self.generation.get();
        let mut cache = self.cache.lock().await;
        if self.rejected.get() {
            return Err(Error::Auth);
        }
        let refreshed_meanwhile = self.generation.get() != seen;
        if refreshed_meanwhile && let Some(error) = &*self.last_error.borrow() {
            return Err(error.clone());
        }
        if (!force || refreshed_meanwhile)
            && let Some(hit) = usable(&cache)
        {
            return Ok(hit);
        }

        let current = self.current.borrow().clone();
        let others = self
            .urls
            .iter()
            .filter(|url| Some(*url) != current.as_ref());
        let mut rejections = 0;
        let mut failure = None;
        for url in current.iter().chain(others) {
            match self.refresh(&mut cache, url).await {
                Ok(fresh) => return Ok(fresh),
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
        if rejections > 0 && rejections == self.urls.len() {
            self.reject();
            return Err(Error::Auth);
        }
        let error = failure.unwrap_or(Error::InvalidUrl);
        self.last_error.replace(Some(error.clone()));
        self.generation.set(self.generation.get() + 1);
        Err(error)
    }

    /// Like `get`, but a refresh only goes through `url`, and a rejection is
    /// left for the caller to judge.
    pub async fn get_via(&self, url: &Url, force: bool) -> Result<String, TokenError> {
        let mut cache = self.cache.lock().await;
        if self.rejected.get() {
            return Err(TokenError::Rejected);
        }
        if !force && let Some((token, _)) = usable(&cache) {
            return Ok(token);
        }
        self.refresh(&mut cache, url).await.map(|(token, _)| token)
    }

    /// Marks the refresh token as dead for good.
    pub fn reject(&self) {
        if !self.rejected.replace(true) {
            self.rejected_signal.notify_one();
        }
    }

    async fn refresh(
        &self,
        cache: &mut Option<Cached>,
        url: &Url,
    ) -> Result<(String, u64), TokenError> {
        let grant = [
            ("grant_type", "refresh_token"),
            ("refresh_token", self.refresh_token.as_str()),
        ];
        let asked_at = Instant::now();
        let fresh = token_request(&self.http, url, grant).await?;
        // Bounded, because adding an absurd value to an Instant panics.
        let lifetime = Duration::from_secs(fresh.expires_in.min(86_400));
        *cache = Some(Cached {
            token: fresh.access_token.clone(),
            renew_at: asked_at + lifetime - MARGIN.min(lifetime / 4),
            expires_at: asked_at + lifetime,
        });
        self.last_error.replace(None);
        self.generation.set(self.generation.get() + 1);
        Ok((fresh.access_token, lifetime.as_secs()))
    }
}

fn usable(cache: &Option<Cached>) -> Option<(String, u64)> {
    let now = Instant::now();
    let cached = cache.as_ref().filter(|cached| now < cached.renew_at)?;
    Some((cached.token.clone(), (cached.expires_at - now).as_secs()))
}
