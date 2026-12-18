use crate::win;

pub struct Strings {
    pub open: &'static str,
    pub settings: &'static str,
    pub quit: &'static str,
    pub offline: &'static str,
    pub unavailable: &'static str,
    pub no_webview: &'static str,
}

static EN: Strings = Strings {
    open: "Open Home Assistant",
    settings: "Settings",
    quit: "Quit",
    offline: "offline",
    unavailable: "unavailable",
    no_webview: "home-rust needs the Microsoft Edge WebView2 Runtime, which is included in Windows 11.\n\nInstall it from https://go.microsoft.com/fwlink/p/?LinkId=2124703 and open home-rust again.",
};

static ES: Strings = Strings {
    open: "Abrir Home Assistant",
    settings: "Ajustes",
    quit: "Salir",
    offline: "sin conexión",
    unavailable: "no disponible",
    no_webview: "home-rust necesita Microsoft Edge WebView2 Runtime, que viene incluido en Windows 11.\n\nInstálalo desde https://go.microsoft.com/fwlink/p/?LinkId=2124703 y vuelve a abrir home-rust.",
};

/// Resolves the `auto` setting to a supported language code.
pub fn resolve(setting: &str) -> &'static str {
    match setting {
        "es" => "es",
        "en" => "en",
        _ => win::system_language(),
    }
}

pub fn strings(language: &str) -> &'static Strings {
    if language == "es" { &ES } else { &EN }
}
