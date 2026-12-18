<p align="center"><img src="assets/icon.png" width="96" alt=""></p>

# home-rust

A lightweight [Home Assistant](https://www.home-assistant.io/) desktop app for Windows, written in Rust.

Your real dashboards in their own window, your favourite devices one click away in the tray, and almost nothing running when you are not looking.

> Independent project, not affiliated with Home Assistant, Nabu Casa or the Open Home Foundation.

## Why it is light

Dashboards are web pages, so something has to render them. home-rust uses WebView2, the engine that Windows already includes, instead of shipping another copy of Chromium. When you close the window to the tray, the engine is **shut down completely** after a minute (configurable). What stays is one small Rust process with a single connection to your server: about 5 MB of private memory, measured on Windows 11 with version 0.1.0.

## Features

- **Full dashboards**, custom cards and themes included: it is the real Home Assistant interface.
- **Works with any Home Assistant**, by local address, `https`, or both. It finds servers on your network, and switches to the external address when the local one does not answer.
- **Tray favourites**: up to 15 lights, switches, scenes, scripts, locks, covers or sensors in the tray menu, with live state and without opening the window.
- **Native Windows notifications** (optional): adds the PC as a `notify.mobile_app_*` target, with no cloud service in between.
- **Global shortcut** to show or hide the window, start with Windows, start minimised, `F11` for full screen.
- English and Spanish, light and dark.

## Install

1. Get `home-rust.exe`. There are no published releases yet, so [build it](#build) or download the `home-rust-windows` artifact from the latest [CI run](https://github.com/danielfinchdev/home-rust/actions/workflows/ci.yml) (needs a GitHub account). There is no installer: put it wherever you like, for example `%LOCALAPPDATA%\Programs\home-rust`.
2. Open it and choose your server.
3. Sign in on your own Home Assistant page.

Requires 64-bit Windows 10 or 11. Windows 11 includes the WebView2 Runtime; on Windows 10 you may need to [install it](https://go.microsoft.com/fwlink/p/?LinkId=2124703).

The executable is not code-signed yet, so SmartScreen may warn you the first time.

## Privacy and security

- No telemetry and no servers of ours. The app's own connections only go to the Home Assistant addresses you enter. Your dashboards and WebView2 may load other things, as in any browser.
- **Prefer `https` if you take the PC to other networks.** The app tries the local address first, and over plain `http` whoever controls the network could impersonate your server and capture the token. With an `https` address, the certificate prevents it.
- You type your password on your Home Assistant page; the app does not read it. It keeps a token, encrypted with Windows DPAPI for your user account, that you can revoke from your Home Assistant profile.
- Only your Home Assistant can ask the app for access. Links to other sites open in your default browser.
- If your server uses a private certificate authority, install its certificate in Windows. There is no option to ignore certificate errors.

| What | Where |
|---|---|
| Settings and encrypted token | `%APPDATA%\home-rust` |
| Web engine cache | `%LOCALAPPDATA%\home-rust` |

To uninstall, turn off *Start with Windows*, sign out, quit, and delete the executable and those two folders. If you turned notifications on, also remove the PC under *Settings › Devices & services › Mobile App* in Home Assistant.

## Notifications

Turn them on in the settings, then use the new service from any automation:

```yaml
action: notify.mobile_app_my_pc
data:
  title: Washing machine
  message: The cycle has finished.
  data:
    clickAction: /lovelace/laundry
```

Notifications arrive while home-rust is running, even with the window closed.

## Known limits

- Servers behind a proxy with its own login page, such as Cloudflare Access, are not supported.
- The microphone (Assist) needs `https`, as in any browser.

## Build

You need [Rust](https://rustup.rs/) and the Visual Studio C++ Build Tools.

```
cargo build --release
cargo test --workspace
```

The protocol client lives in [`crates/ha-client`](crates/ha-client) and also builds on Linux, where CI tests it against a real Home Assistant. Set `HOME_RUST_DATA_DIR` to run a development copy with its own settings.

## Licence

[MIT](LICENSE). Licences of the bundled libraries: [THIRD-PARTY-NOTICES.txt](THIRD-PARTY-NOTICES.txt).
