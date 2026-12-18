use std::{
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::win;

pub const MAX_FAVORITES: usize = 15;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub internal_url: Option<String>,
    pub external_url: Option<String>,
    pub hotkey: String,
    /// Seconds the hidden dashboard stays in memory; `None` keeps it forever.
    pub unload_after_secs: Option<u64>,
    pub start_with_windows: bool,
    pub start_minimized: bool,
    pub close_to_tray: bool,
    pub notifications: bool,
    pub language: String,
    pub favorites: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            internal_url: None,
            external_url: None,
            hotkey: String::new(),
            unload_after_secs: Some(60),
            start_with_windows: false,
            start_minimized: false,
            close_to_tray: true,
            notifications: false,
            language: "auto".into(),
            favorites: Vec::new(),
        }
    }
}

impl Settings {
    /// Applies a partial update from the settings page, rejecting wrong types.
    pub fn merged(&self, patch: &Value) -> Option<Self> {
        let mut value = serde_json::to_value(self).ok()?;
        let fields = value.as_object_mut()?;
        for (key, new) in patch.as_object()? {
            *fields.get_mut(key)? = new.clone();
        }
        let mut merged: Self = serde_json::from_value(value).ok()?;
        merged.sanitize();
        Some(merged)
    }

    fn sanitize(&mut self) {
        if !matches!(self.language.as_str(), "auto" | "en" | "es") {
            self.language = "auto".into();
        }
        let mut seen = std::collections::HashSet::new();
        self.favorites.retain(|id| seen.insert(id.clone()));
        self.favorites.truncate(MAX_FAVORITES);
        // A year is as good as never and cannot overflow a deadline.
        self.unload_after_secs = self.unload_after_secs.map(|secs| secs.min(31_536_000));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Geometry {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub maximized: bool,
}

/// Internal values the user never edits.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub device_id: String,
    pub geometry: Option<Geometry>,
}

/// Kept encrypted: the webhook id is as sensitive as a token.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Credentials {
    pub refresh_token: String,
    pub webhook_id: Option<String>,
}

pub struct Dirs {
    config: PathBuf,
    pub webview: PathBuf,
}

impl Dirs {
    pub fn resolve() -> Self {
        // Lets a test run, or a second profile, live apart from the real one.
        if let Some(root) = std::env::var_os("HOME_RUST_DATA_DIR").map(PathBuf::from) {
            return Self {
                webview: root.join("webview"),
                config: root,
            };
        }
        let base = |name| PathBuf::from(std::env::var_os(name).unwrap_or_default());
        Self {
            config: base("APPDATA").join("home-rust"),
            webview: base("LOCALAPPDATA").join("home-rust").join("webview"),
        }
    }

    pub fn instance_key(&self) -> String {
        use std::hash::{DefaultHasher, Hash, Hasher};
        let mut hasher = DefaultHasher::new();
        self.config
            .to_string_lossy()
            .to_lowercase()
            .hash(&mut hasher);
        format!("{:016x}", hasher.finish())
    }

    pub fn load_settings(&self) -> Settings {
        let mut settings: Settings = read_json(&self.config.join("settings.json"));
        settings.sanitize();
        settings
    }

    pub fn save_settings(&self, settings: &Settings) -> io::Result<()> {
        self.write_json("settings.json", settings)
    }

    pub fn load_state(&self) -> State {
        let mut state: State = read_json(&self.config.join("state.json"));
        if state.device_id.is_empty() {
            state.device_id = win::random_hex();
            let _ = self.save_state(&state);
        }
        state
    }

    pub fn save_state(&self, state: &State) -> io::Result<()> {
        self.write_json("state.json", state)
    }

    pub fn load_credentials(&self) -> Option<Credentials> {
        let sealed = fs::read(self.config.join("credentials.bin")).ok()?;
        let credentials: Credentials = serde_json::from_slice(&win::unprotect(&sealed)?).ok()?;
        (!credentials.refresh_token.is_empty()).then_some(credentials)
    }

    pub fn save_credentials(&self, credentials: &Credentials) -> io::Result<()> {
        let sealed = win::protect(&serde_json::to_vec(credentials)?)
            .ok_or_else(|| io::Error::other("DPAPI failed"))?;
        self.write("credentials.bin", &sealed)
    }

    pub fn delete_credentials(&self) {
        let _ = fs::remove_file(self.config.join("credentials.bin"));
    }

    /// Toasts need the icon as a file.
    pub fn icon_file(&self) -> PathBuf {
        let path = self.config.join("icon.png");
        if !path.exists() {
            let _ = self.write("icon.png", include_bytes!("../assets/icon.png"));
        }
        path
    }

    fn write_json(&self, name: &str, value: &impl Serialize) -> io::Result<()> {
        self.write(name, &serde_json::to_vec_pretty(value)?)
    }

    fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.config)?;
        let temporary = self.config.join(format!("{name}.tmp"));
        fs::write(&temporary, bytes)?;
        fs::rename(temporary, self.config.join(name))
    }
}

fn read_json<T: Default + for<'de> Deserialize<'de>>(path: &Path) -> T {
    let Ok(bytes) = fs::read(path) else {
        return T::default();
    };
    serde_json::from_slice(&bytes).unwrap_or_else(|_| {
        // Keep a damaged file so that the user can recover it by hand.
        let _ = fs::rename(path, path.with_extension("json.bad"));
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn partial_updates_keep_the_rest() {
        let merged = Settings::default()
            .merged(&json!({"close_to_tray": false, "unload_after_secs": null}))
            .unwrap();
        assert!(!merged.close_to_tray);
        assert_eq!(merged.unload_after_secs, None);
        assert_eq!(merged.language, "auto");
    }

    #[test]
    fn rejects_unknown_fields_and_wrong_types() {
        let settings = Settings::default();
        assert!(settings.merged(&json!({"nope": 1})).is_none());
        assert!(settings.merged(&json!({"close_to_tray": "yes"})).is_none());
        assert!(settings.merged(&json!([1])).is_none());
    }

    #[test]
    fn favorites_are_unique_and_capped() {
        let mut ids: Vec<String> = (0..20).map(|n| format!("light.l{n}")).collect();
        ids.insert(1, "light.l0".into());
        let merged = Settings::default()
            .merged(&json!({"favorites": ids}))
            .unwrap();
        assert_eq!(merged.favorites.len(), MAX_FAVORITES);
        assert_eq!(merged.favorites[1], "light.l1");
    }

    #[test]
    fn credentials_round_trip_encrypted() {
        let root = std::env::temp_dir().join(format!("home-rust-test-{}", win::random_hex()));
        let dirs = Dirs {
            webview: root.join("webview"),
            config: root.clone(),
        };
        let credentials = Credentials {
            refresh_token: "example-token".into(),
            webhook_id: None,
        };
        dirs.save_credentials(&credentials).unwrap();
        let raw = fs::read(root.join("credentials.bin")).unwrap();
        assert!(!raw.windows(13).any(|part| part == b"example-token"));
        assert_eq!(
            dirs.load_credentials().unwrap().refresh_token,
            "example-token"
        );
        dirs.delete_credentials();
        assert!(dirs.load_credentials().is_none());
        fs::remove_dir_all(root).unwrap();
    }
}
