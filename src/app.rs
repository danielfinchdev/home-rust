//! The window, the tray icon and everything that happens on the main thread.

use std::{
    cell::RefCell,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

use global_hotkey::{GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState, hotkey::HotKey};
use ha_client::{Device, Entity, Error, Event as HaEvent, Found, Options, Session};
use serde_json::{Value, json};
use tao::{
    dpi::{LogicalSize, PhysicalPosition, PhysicalSize},
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    platform::windows::{IconExtWindows, WindowExtWindows},
    window::{Fullscreen, Icon, Window, WindowBuilder},
};
use tauri_winrt_notification::Toast;
use tray_icon::{MouseButton, MouseButtonState, TrayIconEvent, menu::MenuEvent};
use url::Url;
use wry::{
    MemoryUsageLevel, NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder,
    WebViewExtWindows,
};

use crate::{
    bridge::{self, Request},
    i18n,
    settings::{Credentials, Dirs, Geometry, Settings, State},
    tray::{self, Tray},
    win,
};

const REPOSITORY: &str = "https://github.com/danielfinchdev/home-rust";

enum Message {
    Show,
    ShowOrHide,
    Menu(String),
    Resumed,
    Page {
        source: String,
        body: String,
    },
    OpenLink(String),
    Discovered(Vec<Found>),
    Probed {
        url: String,
        result: Result<(), Error>,
    },
    SignInReady {
        generation: u64,
        result: Result<SignIn, Error>,
    },
    RevokeFailed,
    /// The webview started to show another document.
    Loaded(String),
    ReloadHome,
    Callback(Result<String, Error>),
    SignedIn {
        generation: u64,
        result: Result<String, Error>,
    },
    /// Tagged with the session it belongs to: a replaced session may still
    /// have events in the queue.
    Ha {
        session: u64,
        event: HaEvent,
    },
    Token {
        home: Url,
        result: Result<(String, u64), Error>,
    },
    Entities(Result<Vec<Entity>, Error>),
}

struct SignIn {
    base: Url,
    internal: Option<Url>,
    external: Option<Url>,
    state: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Status {
    None,
    Connecting,
    Connected,
    Offline,
    SignedOut,
}

impl Status {
    fn name(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Connecting => "connecting",
            Self::Connected => "connected",
            Self::Offline => "offline",
            Self::SignedOut => "signed_out",
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Page,
    Home,
    SignIn,
}

/// What the webview may open by itself. Shared with its callbacks.
#[derive(Default)]
struct Policy {
    home: Vec<Url>,
    /// Set while signing in, when the server may send the user through an
    /// identity provider of its own.
    sign_in: Option<String>,
}

struct App {
    dirs: Dirs,
    settings: Settings,
    state: State,
    credentials: Option<Credentials>,
    proxy: EventLoopProxy<Message>,
    window: Window,
    webview: Option<WebView>,
    context: WebContext,
    policy: Rc<RefCell<Policy>>,
    tray: Tray,
    hotkeys: Option<GlobalHotKeyManager>,
    hotkey: Option<HotKey>,
    session: Option<Session>,
    session_id: u64,
    sign_in: Option<SignIn>,
    sign_in_id: u64,
    status: Status,
    last_error: Option<&'static str>,
    base: Option<Url>,
    ha_version: Option<String>,
    entities: Vec<Entity>,
    view: View,
    /// Where the dashboard was when its memory was released.
    last_url: Option<Url>,
    /// The page is only a stand-in until the server answers.
    waiting: bool,
    unload_at: Option<Instant>,
    quit: bool,
}

pub fn run(dirs: Dirs, instance: win::Instance, hidden: bool) {
    let mut settings = dirs.load_settings();
    // The registry is the truth: the user may have changed it in Task Manager.
    settings.start_with_windows = win::autostart_enabled();
    let language = i18n::resolve(&settings.language);
    if wry::webview_version().is_err() {
        win::error_box(i18n::strings(language).no_webview);
        return;
    }
    win::register_app_id(&dirs.icon_file());

    let event_loop = EventLoopBuilder::<Message>::with_user_event().build();
    forward_events(&event_loop.create_proxy(), instance);

    let mut app = match App::new(dirs, settings, &event_loop, event_loop.create_proxy()) {
        Ok(app) => app,
        Err(error) => {
            win::error_box(&format!("home-rust: {error}"));
            return;
        }
    };
    app.refresh_tray();
    app.start_session();
    // Without an account there is nothing to do in the background.
    if app.credentials.is_none() || !(hidden || app.settings.start_minimized) {
        app.show();
    }

    event_loop.run(move |event, _, flow| {
        match event {
            Event::UserEvent(message) => app.handle(message),
            Event::WindowEvent { event, .. } => app.window_event(&event),
            Event::LoopDestroyed => app.save_geometry(),
            _ => {}
        }
        if app.unload_at.is_some_and(|at| Instant::now() >= at) {
            app.unload();
        }
        *flow = match app.unload_at {
            _ if app.quit => ControlFlow::Exit,
            Some(at) => ControlFlow::WaitUntil(at),
            None => ControlFlow::Wait,
        };
    });
}

fn forward_events(proxy: &EventLoopProxy<Message>, instance: win::Instance) {
    let sender = proxy.clone();
    instance.on_relaunch(move || drop(sender.send_event(Message::Show)));
    let sender = proxy.clone();
    win::on_resume(move || drop(sender.send_event(Message::Resumed)));
    let sender = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = sender.send_event(Message::Menu(event.id.0));
    })));
    let sender = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = sender.send_event(Message::Show);
        }
    }));
    let sender = proxy.clone();
    GlobalHotKeyEvent::set_event_handler(Some(move |event: GlobalHotKeyEvent| {
        if event.state == HotKeyState::Pressed {
            let _ = sender.send_event(Message::ShowOrHide);
        }
    }));
}

impl App {
    fn new(
        dirs: Dirs,
        settings: Settings,
        target: &EventLoopWindowTarget<Message>,
        proxy: EventLoopProxy<Message>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let state = dirs.load_state();
        let window = build_window(target, state.geometry)?;
        let mut app = Self {
            credentials: dirs.load_credentials(),
            context: WebContext::new(Some(dirs.webview.clone())),
            dirs,
            settings,
            state,
            proxy,
            window,
            webview: None,
            policy: Rc::default(),
            tray: Tray::new()?,
            hotkeys: GlobalHotKeyManager::new().ok(),
            hotkey: None,
            session: None,
            session_id: 0,
            sign_in: None,
            sign_in_id: 0,
            status: Status::None,
            last_error: None,
            base: None,
            ha_version: None,
            entities: Vec::new(),
            view: View::Page,
            last_url: None,
            waiting: false,
            unload_at: None,
            quit: false,
        };
        let hotkey = app.settings.hotkey.clone();
        app.set_hotkey(&hotkey);
        Ok(app)
    }

    fn handle(&mut self, message: Message) {
        match message {
            Message::Show => self.show(),
            Message::ShowOrHide => {
                if self.window.is_visible() && win::is_foreground(self.window.hwnd()) {
                    self.hide();
                } else {
                    self.show();
                }
            }
            Message::Menu(id) => self.menu(&id),
            Message::Resumed => {
                if let Some(session) = &self.session {
                    session.reconnect();
                }
            }
            Message::Page { source, body } => {
                let request = bridge::parse(&source, &body, &self.policy.borrow().home);
                if let Some(request) = request {
                    self.request(request, &source);
                }
            }
            Message::OpenLink(link) => self.open_link(&link),
            Message::Discovered(instances) => {
                self.post(&json!({"type": "discovered", "instances": instances}));
            }
            Message::Probed { url, result } => {
                let error = result.as_ref().err().map(error_code);
                self.post(&json!({
                    "type": "probe", "url": url, "ok": result.is_ok(), "error": error,
                }));
            }
            Message::SignInReady { generation, result } if generation == self.sign_in_id => {
                match result {
                    Ok(sign_in) => self.open_sign_in(sign_in),
                    Err(error) => self.post_error(error_code(&error)),
                }
            }
            Message::SignInReady { .. } => {}
            Message::RevokeFailed => self.post_error("revoke_failed"),
            Message::Loaded(url) => self.loaded(&url),
            Message::ReloadHome => self.open_home(),
            Message::Callback(Ok(code)) => self.exchange(code),
            Message::Callback(Err(error)) => self.sign_in_failed(&error),
            Message::SignedIn { generation, result } if generation == self.sign_in_id => {
                match result {
                    Ok(refresh_token) => self.signed_in(refresh_token),
                    Err(error) => self.sign_in_failed(&error),
                }
            }
            Message::SignedIn { .. } => {}
            Message::Ha { session, event } if session == self.session_id => self.ha_event(event),
            Message::Ha { .. } => {}
            Message::Token { home, result } => {
                self.run_script(&bridge::auth_reply(&home, result.ok()));
            }
            Message::Entities(result) => {
                let error = result.as_ref().err().map(error_code);
                let items = result.unwrap_or_default();
                self.post(&json!({"type": "entities", "items": items, "error": error}));
            }
        }
    }

    fn window_event(&mut self, event: &WindowEvent) {
        match event {
            WindowEvent::CloseRequested if self.settings.close_to_tray => self.hide(),
            WindowEvent::CloseRequested => self.quit = true,
            WindowEvent::Focused(true) => {
                if let Some(webview) = &self.webview {
                    let _ = webview.focus();
                }
            }
            _ => {}
        }
    }

    fn menu(&mut self, id: &str) {
        match id {
            tray::OPEN => self.show(),
            tray::SETTINGS => self.show_settings(),
            tray::QUIT => self.quit = true,
            _ => {
                if let (Some(entity), Some(session)) =
                    (id.strip_prefix(tray::ENTITY_PREFIX), &self.session)
                {
                    session.activate(entity.to_owned());
                }
                // Windows ticks the item by itself; show the real state until
                // Home Assistant reports the change.
                self.refresh_tray();
            }
        }
    }

    fn request(&mut self, request: Request, source: &str) {
        match request {
            Request::Fullscreen => {
                let next = match self.window.fullscreen() {
                    Some(_) => None,
                    None => Some(Fullscreen::Borderless(None)),
                };
                self.window.set_fullscreen(next);
            }
            Request::Auth { force } => self.send_token(source, force),
            Request::Revoke => {
                if let Ok(home) = Url::parse(source) {
                    self.run_script(&bridge::revoke_reply(&home));
                }
                self.sign_out();
            }
            Request::ShowSettings => self.show_settings(),
            Request::Ready => {
                self.post_state();
                // A failed sign-in is reported once; a lost connection persists.
                if self.status != Status::Offline {
                    self.last_error = None;
                }
            }
            Request::Discover => {
                self.background(|| Message::Discovered(ha_client::discover(Duration::from_secs(4))))
            }
            Request::Probe(url) => self.background(move || Message::Probed {
                result: ha_client::normalize_url(&url).and_then(|base| ha_client::probe(&base)),
                url,
            }),
            Request::Connect { internal, external } => {
                // A newer attempt replaces this one.
                self.cancel_sign_in();
                let generation = self.sign_in_id;
                self.background(move || Message::SignInReady {
                    generation,
                    result: prepare_sign_in(&internal, &external),
                });
            }
            Request::CancelConnect => self.cancel_sign_in(),
            Request::Save(patch) => self.save(&patch),
            Request::ListEntities => {
                let proxy = self.proxy.clone();
                match &self.session {
                    Some(session) => session.list_entities(move |result| {
                        let _ = proxy.send_event(Message::Entities(result));
                    }),
                    None => self.handle(Message::Entities(Err(Error::Auth))),
                }
            }
            Request::SignOut => self.sign_out(),
            Request::OpenHome => self.open_home(),
            Request::OpenRepo => win::open_in_browser(REPOSITORY),
        }
    }

    // Window and webview

    fn show(&mut self) {
        self.unload_at = None;
        if self.webview.is_none() {
            let url = self.home_url();
            self.view = if url.is_some() {
                View::Home
            } else {
                View::Page
            };
            self.waiting = url.is_none() && self.session.is_some();
            self.build_webview(url.as_ref().map_or(bridge::PAGE, Url::as_str));
        }
        if let Some(webview) = &self.webview {
            let _ = webview.set_memory_usage_level(MemoryUsageLevel::Normal);
            let _ = webview.set_visible(true);
        }
        if self.window.is_minimized() {
            self.window.set_minimized(false);
        }
        self.window.set_visible(true);
        self.window.set_focus();
    }

    fn hide(&mut self) {
        self.save_geometry();
        self.window.set_visible(false);
        if let Some(webview) = &self.webview {
            let _ = webview.set_visible(false);
            let _ = webview.set_memory_usage_level(MemoryUsageLevel::Low);
        }
        self.unload_at = self
            .settings
            .unload_after_secs
            .map(|secs| Instant::now() + Duration::from_secs(secs));
    }

    /// Closes the web engine. Its processes hold nearly all the memory.
    fn unload(&mut self) {
        self.unload_at = None;
        if self.view == View::Home {
            self.remember_path();
        }
        self.cancel_sign_in();
        self.webview = None;
    }

    fn remember_path(&mut self) {
        let current = self.webview.as_ref().and_then(|view| view.url().ok());
        if let Some(url) = current.and_then(|url| Url::parse(&url).ok())
            && self.is_home(&url)
        {
            self.last_url = Some(url);
        }
    }

    fn is_home(&self, url: &Url) -> bool {
        let policy = self.policy.borrow();
        policy
            .home
            .iter()
            .any(|home| bridge::same_origin(home, url))
    }

    fn build_webview(&mut self, url: &str) {
        let policy = self.policy.clone();
        let navigation = self.proxy.clone();
        let links = self.proxy.clone();
        let loads = self.proxy.clone();
        let messages = self.proxy.clone();
        let result = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_url(url)
            .with_initialization_script(bridge::INIT_SCRIPT)
            .with_custom_protocol(bridge::PROTOCOL.into(), |_, request| {
                bridge::serve(request.uri().path())
            })
            .with_ipc_handler(move |request| {
                let _ = messages.send_event(Message::Page {
                    source: request.uri().to_string(),
                    body: request.into_body(),
                });
            })
            .with_on_page_load_handler(move |event, url| {
                if matches!(event, PageLoadEvent::Started) {
                    let _ = loads.send_event(Message::Loaded(url));
                }
            })
            .with_navigation_handler(move |url| navigate(&url, &policy.borrow(), &navigation))
            .with_new_window_req_handler(move |url, _| {
                let _ = links.send_event(Message::OpenLink(url));
                NewWindowResponse::Deny
            })
            .with_hotkeys_zoom(true)
            .with_devtools(cfg!(debug_assertions))
            .build(&self.window);
        match result {
            Ok(webview) => self.webview = Some(webview),
            Err(error) => win::error_box(&format!("WebView2: {error}")),
        }
    }

    fn load(&mut self, view: View, url: &str) {
        self.view = view;
        if let Some(webview) = &self.webview {
            let _ = webview.load_url(url);
        }
    }

    /// Keeps `view` true when the user goes back or forward in the history.
    fn loaded(&mut self, url: &str) {
        let Ok(url) = Url::parse(url) else {
            return;
        };
        if bridge::is_page(&url) {
            if self.sign_in.is_some() {
                self.cancel_sign_in();
            }
            self.view = View::Page;
        } else if self.sign_in.is_none() && self.is_home(&url) {
            self.view = View::Home;
        }
    }

    fn run_script(&self, script: &str) {
        if let Some(webview) = &self.webview {
            let _ = webview.evaluate_script(script);
        }
    }

    fn show_settings(&mut self) {
        if self.view == View::Home {
            self.remember_path();
        }
        self.waiting = false;
        self.cancel_sign_in();
        if self.webview.is_none() {
            self.view = View::Page;
            self.build_webview(bridge::PAGE);
        } else if self.view != View::Page {
            self.load(View::Page, bridge::PAGE);
        }
        self.show();
    }

    fn open_home(&mut self) {
        if let Some(url) = self.home_url() {
            self.load(View::Home, url.as_str());
        }
    }

    /// The dashboard address, once a server has answered.
    fn home_url(&self) -> Option<Url> {
        let mut url = self.base.clone()?;
        if let Some(last) = &self.last_url {
            url.set_path(last.path());
            url.set_fragment(last.fragment());
            let query = last.query_pairs().filter(|(key, _)| key != "external_auth");
            url.query_pairs_mut().extend_pairs(query);
        }
        url.query_pairs_mut().append_pair("external_auth", "1");
        Some(url)
    }

    /// Links from pages and notifications. Dashboard links stay in the app.
    fn open_link(&mut self, link: &str) {
        let url = match (&self.base, Url::parse(link)) {
            (_, Ok(url)) => url,
            (Some(base), Err(_)) if link.starts_with('/') => match base.join(link) {
                Ok(url) => url,
                Err(_) => return,
            },
            _ => return,
        };
        // Files the server offers open in the browser, like any download.
        let file = url.path().starts_with("/api/") || url.path().starts_with("/local/");
        if self.is_home(&url) && !file && self.status != Status::SignedOut {
            self.last_url = Some(url);
            self.open_home();
            self.show();
        } else {
            win::open_in_browser(url.as_str());
        }
    }

    fn save_geometry(&mut self) {
        if self.window.is_minimized() || self.window.fullscreen().is_some() {
            return;
        }
        let maximized = self.window.is_maximized();
        let geometry = match self.state.geometry {
            // Keep the size to go back to when the window is restored.
            Some(previous) if maximized => Geometry {
                maximized,
                ..previous
            },
            _ => {
                let position = self.window.outer_position().unwrap_or_default();
                let size = self.window.inner_size();
                Geometry {
                    x: position.x,
                    y: position.y,
                    width: size.width,
                    height: size.height,
                    maximized,
                }
            }
        };
        if self.state.geometry != Some(geometry) {
            self.state.geometry = Some(geometry);
            let _ = self.dirs.save_state(&self.state);
        }
    }

    // Settings page

    fn post(&self, message: &Value) {
        self.run_script(&bridge::page_message(message));
    }

    fn post_error(&self, code: &str) {
        self.post(&json!({"type": "error", "code": code}));
    }

    fn post_state(&self) {
        self.post(&json!({
            "type": "state",
            "settings": self.settings,
            "connection": {
                "status": self.status.name(),
                "base": self.base.as_ref().map(Url::as_str),
                "ha_version": self.ha_version,
                "error": self.last_error,
            },
            "app_version": env!("CARGO_PKG_VERSION"),
            "language": i18n::resolve(&self.settings.language),
        }));
    }

    fn save(&mut self, patch: &Value) {
        let Some(mut new) = self.settings.merged(patch) else {
            return self.post_error("save_failed");
        };
        // Addresses only change by signing in: the stored token must never
        // reach a server that did not issue it.
        new.internal_url.clone_from(&self.settings.internal_url);
        new.external_url.clone_from(&self.settings.external_url);

        let mut error = None;
        if new.hotkey != self.settings.hotkey && !self.set_hotkey(&new.hotkey) {
            new.hotkey.clone_from(&self.settings.hotkey);
            let previous = new.hotkey.clone();
            self.set_hotkey(&previous);
            error = Some("hotkey_in_use");
        }
        if new.start_with_windows != self.settings.start_with_windows
            && !win::set_autostart(new.start_with_windows)
        {
            new.start_with_windows = self.settings.start_with_windows;
            error = Some("save_failed");
        }
        if self.dirs.save_settings(&new).is_err() {
            error = Some("save_failed");
        }
        let old = std::mem::replace(&mut self.settings, new);
        if old.notifications != self.settings.notifications {
            self.start_session();
        } else if old.favorites != self.settings.favorites {
            if let Some(session) = &self.session {
                session.set_favorites(self.settings.favorites.clone());
            }
            let favorites = &self.settings.favorites;
            self.entities.retain(|e| favorites.contains(&e.entity_id));
        }
        self.refresh_tray();
        if let Some(code) = error {
            self.post_error(code);
        }
        self.post_state();
    }

    fn set_hotkey(&mut self, text: &str) -> bool {
        let Some(manager) = &self.hotkeys else {
            return text.is_empty();
        };
        if let Some(old) = self.hotkey.take() {
            let _ = manager.unregister(old);
        }
        if text.is_empty() {
            return true;
        }
        match text.parse::<HotKey>() {
            Ok(hotkey) if manager.register(hotkey).is_ok() => {
                self.hotkey = Some(hotkey);
                true
            }
            _ => false,
        }
    }

    fn refresh_tray(&mut self) {
        let strings = i18n::strings(i18n::resolve(&self.settings.language));
        let online = self.status == Status::Connected;
        self.tray.update(strings, &self.entities, online);
    }

    // Signing in and out

    fn background(&self, work: impl FnOnce() -> Message + Send + 'static) {
        let proxy = self.proxy.clone();
        std::thread::spawn(move || drop(proxy.send_event(work())));
    }

    fn open_sign_in(&mut self, sign_in: SignIn) {
        if self.view != View::Page || self.webview.is_none() {
            return; // The user moved on while the server was being checked.
        }
        self.policy.borrow_mut().sign_in = Some(sign_in.state.clone());
        let url = ha_client::authorize_url(&sign_in.base, &sign_in.state);
        self.sign_in = Some(sign_in);
        self.load(View::SignIn, url.as_str());
    }

    fn cancel_sign_in(&mut self) {
        self.sign_in_id += 1;
        self.sign_in = None;
        self.policy.borrow_mut().sign_in = None;
    }

    fn exchange(&mut self, code: String) {
        let Some(sign_in) = &self.sign_in else {
            return;
        };
        self.policy.borrow_mut().sign_in = None;
        let (base, generation) = (sign_in.base.clone(), self.sign_in_id);
        self.background(move || Message::SignedIn {
            generation,
            result: ha_client::exchange_code(&base, &code),
        });
    }

    fn sign_in_failed(&mut self, error: &Error) {
        self.cancel_sign_in();
        self.last_error = Some(error_code(error));
        self.load(View::Page, bridge::PAGE);
    }

    fn signed_in(&mut self, refresh_token: String) {
        let Some(sign_in) = self.sign_in.take() else {
            return;
        };
        self.cancel_sign_in();
        if let Some(old) = self.credentials.take() {
            let urls = self.urls();
            std::thread::spawn(move || revoke_everywhere(&urls, &old.refresh_token));
        }
        // In this order, a failure half way can never pair the old token with
        // the new server.
        self.dirs.delete_credentials();
        self.settings.internal_url = sign_in.internal.map(String::from);
        self.settings.external_url = sign_in.external.map(String::from);
        let credentials = Credentials {
            refresh_token,
            webhook_id: None,
        };
        let saved = self.dirs.save_settings(&self.settings).is_ok()
            && self.dirs.save_credentials(&credentials).is_ok();
        self.credentials = Some(credentials);
        self.last_url = None;
        self.entities.clear();
        self.start_session();
        self.base = Some(sign_in.base);
        if saved {
            self.open_home();
        } else {
            self.load(View::Page, bridge::PAGE);
            self.last_error = Some("save_failed");
        }
    }

    fn sign_out(&mut self) {
        self.session = None;
        self.session_id += 1;
        if let Some(credentials) = self.credentials.take() {
            let (urls, proxy) = (self.urls(), self.proxy.clone());
            std::thread::spawn(move || {
                if !revoke_everywhere(&urls, &credentials.refresh_token) {
                    let _ = proxy.send_event(Message::RevokeFailed);
                }
            });
        }
        self.dirs.delete_credentials();
        if let Some(webview) = &self.webview {
            let _ = webview.clear_all_browsing_data();
        }
        self.lost_account();
    }

    /// The account is gone, by choice or because the server withdrew it.
    fn lost_account(&mut self) {
        self.session = None;
        self.session_id += 1;
        self.credentials = None;
        self.base = None;
        self.ha_version = None;
        self.last_url = None;
        self.last_error = None;
        self.entities.clear();
        self.policy.borrow_mut().home.clear();
        self.status = Status::SignedOut;
        self.refresh_tray();
        if self.view == View::Home {
            self.load(View::Page, bridge::PAGE);
        } else {
            self.post_state();
        }
    }

    // Home Assistant

    fn urls(&self) -> Vec<Url> {
        [&self.settings.internal_url, &self.settings.external_url]
            .into_iter()
            .flatten()
            .filter_map(|url| ha_client::normalize_url(url).ok())
            .collect()
    }

    fn start_session(&mut self) {
        self.session = None;
        self.session_id += 1;
        let urls = self.urls();
        let Some(credentials) = self.credentials.as_ref().filter(|_| !urls.is_empty()) else {
            let configured = !urls.is_empty();
            self.status = if configured {
                Status::SignedOut
            } else {
                Status::None
            };
            return;
        };
        self.policy.borrow_mut().home.clone_from(&urls);
        self.status = Status::Connecting;
        let device = self.settings.notifications.then(|| Device {
            device_id: self.state.device_id.clone(),
            device_name: win::device_name(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            os_version: "Windows".into(),
            webhook_id: credentials.webhook_id.clone(),
        });
        let options = Options {
            urls,
            refresh_token: credentials.refresh_token.clone(),
            favorites: self.settings.favorites.clone(),
            device,
        };
        let (proxy, session) = (self.proxy.clone(), self.session_id);
        self.session = Some(Session::start(options, move |event| {
            let _ = proxy.send_event(Message::Ha { session, event });
        }));
    }

    fn ha_event(&mut self, event: HaEvent) {
        match event {
            HaEvent::Connecting => {
                // Retries happen in the background; "offline" says more.
                if self.status != Status::Offline {
                    self.status = Status::Connecting;
                }
            }
            HaEvent::Connected { base, ha_version } => {
                let moved = self.base.as_ref() != Some(&base);
                let waiting = std::mem::take(&mut self.waiting) && self.view == View::Page;
                self.status = Status::Connected;
                self.last_error = None;
                self.ha_version = Some(ha_version);
                if moved && self.view == View::Home {
                    self.remember_path();
                }
                self.base = Some(base);
                // Follow the server from the home address to the remote one,
                // and leave the waiting page once there is something to show.
                if (moved && self.view == View::Home) || waiting {
                    self.open_home();
                } else if self.view == View::Home {
                    self.recover_home();
                }
            }
            HaEvent::Disconnected { reason } => {
                self.status = Status::Offline;
                self.last_error = Some(error_code(&reason));
            }
            HaEvent::SignedOut => {
                // The encrypted token stays until the next sign-in: another
                // server at the same address must not be able to erase it.
                return self.lost_account();
            }
            HaEvent::Registered { webhook_id } => {
                if let Some(credentials) = &mut self.credentials {
                    credentials.webhook_id = Some(webhook_id);
                    let _ = self.dirs.save_credentials(credentials);
                }
                return;
            }
            HaEvent::States(entities) => {
                self.entities = entities;
                return self.refresh_tray();
            }
            HaEvent::Notification {
                title,
                message,
                click_url,
            } => return self.notify(title, &message, click_url),
        }
        self.refresh_tray();
        self.post_state();
    }

    /// Reloads the dashboard if the web engine is showing its own error page.
    fn recover_home(&self) {
        let proxy = self.proxy.clone();
        if let Some(webview) = &self.webview {
            let check = "location.protocol === 'chrome-error:'";
            let _ = webview.evaluate_script_with_callback(check, move |failed| {
                if failed == "true" {
                    let _ = proxy.send_event(Message::ReloadHome);
                }
            });
        }
    }

    fn send_token(&self, source: &str, force: bool) {
        let Ok(home) = Url::parse(source) else {
            return;
        };
        match &self.session {
            Some(session) => {
                let proxy = self.proxy.clone();
                session.access_token(force, move |result| {
                    let _ = proxy.send_event(Message::Token { home, result });
                });
            }
            None => self.run_script(&bridge::auth_reply(&home, None)),
        }
    }

    fn notify(&self, title: Option<String>, message: &str, click_url: Option<String>) {
        let proxy = self.proxy.clone();
        let _ = Toast::new(win::APP_ID)
            .title(title.as_deref().unwrap_or("Home Assistant"))
            .text1(message)
            .on_activated(move |_| {
                let _ = proxy.send_event(match &click_url {
                    Some(url) => Message::OpenLink(url.clone()),
                    None => Message::Show,
                });
                Ok(())
            })
            .show();
    }
}

fn navigate(url: &str, policy: &Policy, proxy: &EventLoopProxy<Message>) -> bool {
    let Ok(parsed) = Url::parse(url) else {
        return false;
    };
    if let Some(state) = &policy.sign_in
        && let Some(result) = ha_client::parse_callback(&parsed, state)
    {
        let _ = proxy.send_event(Message::Callback(result));
        return false;
    }
    let known = bridge::is_page(&parsed)
        || policy
            .home
            .iter()
            .any(|home| bridge::same_origin(home, &parsed));
    let web = matches!(parsed.scheme(), "http" | "https");
    if known || url == "about:blank" || (policy.sign_in.is_some() && web) {
        return true;
    }
    let _ = proxy.send_event(Message::OpenLink(url.to_owned()));
    false
}

fn prepare_sign_in(internal: &str, external: &str) -> Result<SignIn, Error> {
    let parse = |text: &str| match text.trim() {
        "" => Ok(None),
        text => ha_client::normalize_url(text).map(Some),
    };
    let (internal, external) = (parse(internal)?, parse(external)?);
    let mut result = Err(Error::InvalidUrl);
    for base in [&internal, &external].into_iter().flatten() {
        result = ha_client::probe(base).map(|()| base.clone());
        if result.is_ok() {
            break;
        }
    }
    Ok(SignIn {
        base: result?,
        internal,
        external,
        state: win::random_hex(),
    })
}

/// Only one of the addresses has to accept it: they are the same server.
fn revoke_everywhere(urls: &[Url], refresh_token: &str) -> bool {
    urls.iter()
        .any(|url| ha_client::revoke(url, refresh_token).is_ok())
}

fn error_code(error: &Error) -> &'static str {
    match error {
        Error::InvalidUrl => "invalid_url",
        Error::Network(_) | Error::Protocol(_) => "network",
        Error::NotHomeAssistant => "not_home_assistant",
        Error::Auth => "auth",
    }
}

fn build_window(
    target: &EventLoopWindowTarget<Message>,
    geometry: Option<Geometry>,
) -> Result<Window, Box<dyn std::error::Error>> {
    // A monitor may have been unplugged since the position was saved.
    let geometry = geometry.filter(|saved| {
        target.available_monitors().any(|monitor| {
            let (position, size) = (monitor.position(), monitor.size());
            let (x, y) = (saved.x + 100, saved.y + 20);
            (position.x..position.x + size.width as i32).contains(&x)
                && (position.y..position.y + size.height as i32).contains(&y)
        })
    });
    let mut builder = WindowBuilder::new()
        .with_title("home-rust")
        .with_window_icon(Some(Icon::from_resource(1, None)?))
        .with_min_inner_size(LogicalSize::new(420.0, 500.0))
        .with_visible(false);
    builder = match geometry {
        Some(saved) => builder
            .with_position(PhysicalPosition::new(saved.x, saved.y))
            .with_inner_size(PhysicalSize::new(saved.width, saved.height))
            .with_maximized(saved.maximized),
        None => builder.with_inner_size(LogicalSize::new(1100.0, 750.0)),
    };
    Ok(builder.build(target)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sign_in_needs_an_address() {
        assert!(matches!(prepare_sign_in(" ", ""), Err(Error::InvalidUrl)));
        assert!(prepare_sign_in("file:///c:/", "").is_err());
    }
}
