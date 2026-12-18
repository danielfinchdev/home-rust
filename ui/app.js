"use strict";

const TEXT = {
  en: {
    welcome: "Your home, on your desktop",
    welcome_lead: "Choose your Home Assistant to get started.",
    sign_in_title: "Sign in to Home Assistant",
    sign_in_lead: "Check the address and connect to sign in.",
    found_title: "On your network",
    searching: "Searching…",
    none_found: "Nothing found. Enter the address below.",
    found_status: "Select one or enter the address below.",
    search_again: "Search again",
    address: "Home Assistant address",
    address_hint: "A name or IP address. Port 8123 is used if you leave it out.",
    external_summary: "Add an address for when you’re away",
    external_label: "Away address (optional)",
    external_hint: "Used when the home address can’t be reached. Include https:// if you use it.",
    connect: "Connect",
    connect_anyway: "Connect anyway",
    checking: "Checking…",
    opening: "Opening sign-in…",
    sign_in_note: "You’ll sign in on your own Home Assistant page. This app never sees your password.",
    e_required: "Enter your Home Assistant address.",
    e_invalid_url: "That address isn’t valid. Try something like homeassistant.local or 192.168.1.10:8123.",
    e_network: "No response from this address. Check that Home Assistant is running and that this PC can reach it.",
    e_network_other: "This address isn’t responding from here. If that’s expected, you can connect anyway.",
    e_not_home_assistant: "Something answered, but it isn’t Home Assistant. Check the address and port.",
    e_auth: "Home Assistant didn’t accept the sign-in. Try again.",
    e_network_conn: "Home Assistant didn’t respond. Check your network and try again.",
    e_save_failed: "The change couldn’t be saved, so the previous setting is back. Try again.",
    e_revoke_failed: "You’re signed out on this PC, but Home Assistant couldn’t be told. Remove the home-rust session from your Home Assistant profile.",
    e_hotkey_in_use: "Another app already uses that shortcut. Choose a different one.",
    e_generic: "That didn’t work. Try again.",
    settings: "Settings",
    open_home: "Open dashboard",
    connection: "Connection",
    s_connected: "Connected",
    s_connecting: "Connecting…",
    s_offline: "Can’t reach Home Assistant",
    s_offline_d: "The app keeps trying in the background. You can also try now.",
    s_signed_out: "You’re signed out",
    s_signed_out_d: "Sign in again to use Home Assistant on this PC.",
    version_ha: "Home Assistant {v} at {base}",
    retry: "Try again",
    sign_in_again: "Sign in again",
    home_address: "Home address",
    away_address: "Away address",
    not_set: "Not set",
    change: "Change addresses",
    sign_out: "Sign out",
    sign_out_q: "Sign out on this PC? You’ll need to sign in again to use Home Assistant here.",
    cancel: "Cancel",
    favourites: "Tray favourites",
    fav_help: "Control these from the tray icon menu, in this order.",
    fav_add: "Add a device, scene or sensor",
    fav_count: "{n} of {max} favourites",
    fav_full: "You’ve reached {max} favourites. Remove one to add another.",
    fav_loading: "Loading your entities…",
    fav_offline: "Connect to Home Assistant to add favourites.",
    fav_failed: "Your entities couldn’t be loaded. Click the search box to try again.",
    fav_empty: "Home Assistant has no entities to add.",
    fav_no_match: "No matches. Try another name.",
    fav_more: "{n} more. Type to narrow the list.",
    fav_added: "{name} added",
    fav_removed: "{name} removed",
    fav_moved: "{name}: position {n}",
    up: "Move {name} up",
    down: "Move {name} down",
    remove: "Remove {name}",
    window: "Window",
    close_to_tray: "Keep running when closed",
    close_to_tray_d: "Closing the window leaves the app in the tray.",
    unload: "Free memory when hidden",
    unload_d: "The dashboard takes a moment to load again afterwards.",
    unload_0: "Immediately",
    unload_60: "After 1 minute",
    unload_600: "After 10 minutes",
    unload_never: "Never",
    hotkey: "Keyboard shortcut",
    hotkey_d: "Shows or hides the window from any app.",
    hotkey_press: "Press keys…",
    hotkey_none: "Set shortcut",
    hotkey_clear: "Remove shortcut",
    hotkey_bad: "Combine Ctrl or Alt with a letter, number or function key.",
    start_min: "Start in the tray",
    start_min_d: "The window stays hidden until you open it.",
    system: "Windows",
    autostart: "Start with Windows",
    notifications: "Home Assistant notifications",
    notifications_d: "Shows them as Windows notifications. Adds this PC as a device in Home Assistant.",
    language: "Language",
    lang_auto: "Same as Windows",
    about: "About",
    about_text: "Open source under the MIT License. Independent project, not affiliated with Home Assistant.",
    repo: "View the code on GitHub",
    saved: "Saved",
  },
  es: {
    welcome: "Tu casa, en tu escritorio",
    welcome_lead: "Elige tu Home Assistant para empezar.",
    sign_in_title: "Inicia sesión en Home Assistant",
    sign_in_lead: "Revisa la dirección y conecta para iniciar sesión.",
    found_title: "En tu red",
    searching: "Buscando…",
    none_found: "No se ha encontrado ninguno. Escribe la dirección abajo.",
    found_status: "Elige uno o escribe la dirección abajo.",
    search_again: "Buscar de nuevo",
    address: "Dirección de Home Assistant",
    address_hint: "Un nombre o una IP. Si no pones puerto, se usa el 8123.",
    external_summary: "Añadir una dirección para fuera de casa",
    external_label: "Dirección fuera de casa (opcional)",
    external_hint: "Se usa cuando la de casa no responde. Incluye https:// si lo usas.",
    connect: "Conectar",
    connect_anyway: "Conectar igualmente",
    checking: "Comprobando…",
    opening: "Abriendo el inicio de sesión…",
    sign_in_note: "Inicias sesión en la página de tu propio Home Assistant. Esta app nunca ve tu contraseña.",
    e_required: "Escribe la dirección de tu Home Assistant.",
    e_invalid_url: "Esa dirección no es válida. Prueba con algo como homeassistant.local o 192.168.1.10:8123.",
    e_network: "Esta dirección no responde. Comprueba que Home Assistant está encendido y que este PC puede llegar a él.",
    e_network_other: "Esta dirección no responde desde aquí. Si es lo normal, puedes conectar igualmente.",
    e_not_home_assistant: "Algo ha respondido, pero no es Home Assistant. Revisa la dirección y el puerto.",
    e_auth: "Home Assistant no ha aceptado el inicio de sesión. Inténtalo de nuevo.",
    e_network_conn: "Home Assistant no ha respondido. Revisa tu red e inténtalo de nuevo.",
    e_save_failed: "No se ha podido guardar el cambio y se ha recuperado el ajuste anterior. Inténtalo de nuevo.",
    e_revoke_failed: "Has cerrado sesión en este PC, pero no se ha podido avisar a Home Assistant. Quita la sesión de home-rust desde tu perfil de Home Assistant.",
    e_hotkey_in_use: "Otra aplicación ya usa ese atajo. Elige otro.",
    e_generic: "No ha funcionado. Inténtalo de nuevo.",
    settings: "Ajustes",
    open_home: "Abrir el panel",
    connection: "Conexión",
    s_connected: "Conectado",
    s_connecting: "Conectando…",
    s_offline: "No se puede conectar con Home Assistant",
    s_offline_d: "La app lo sigue intentando en segundo plano. También puedes probar ahora.",
    s_signed_out: "Tu sesión está cerrada",
    s_signed_out_d: "Vuelve a iniciarla para usar Home Assistant en este PC.",
    version_ha: "Home Assistant {v} en {base}",
    retry: "Reintentar",
    sign_in_again: "Iniciar sesión de nuevo",
    home_address: "Dirección en casa",
    away_address: "Dirección fuera de casa",
    not_set: "Sin definir",
    change: "Cambiar direcciones",
    sign_out: "Cerrar sesión",
    sign_out_q: "¿Cerrar sesión en este PC? Tendrás que volver a iniciarla para usar Home Assistant aquí.",
    cancel: "Cancelar",
    favourites: "Favoritos de la bandeja",
    fav_help: "Contrólalos desde el menú del icono de la bandeja, en este orden.",
    fav_add: "Añadir un dispositivo, escena o sensor",
    fav_count: "{n} de {max} favoritos",
    fav_full: "Has llegado a {max} favoritos. Quita uno para añadir otro.",
    fav_loading: "Cargando tus entidades…",
    fav_offline: "Conecta con Home Assistant para añadir favoritos.",
    fav_failed: "No se han podido cargar tus entidades. Haz clic en el buscador para reintentarlo.",
    fav_empty: "Home Assistant no tiene entidades que añadir.",
    fav_no_match: "Sin resultados. Prueba con otro nombre.",
    fav_more: "{n} más. Escribe para acotar la lista.",
    fav_added: "{name}: añadido",
    fav_removed: "{name}: quitado",
    fav_moved: "{name}: posición {n}",
    up: "Subir {name}",
    down: "Bajar {name}",
    remove: "Quitar {name}",
    window: "Ventana",
    close_to_tray: "Seguir en marcha al cerrar",
    close_to_tray_d: "Al cerrar la ventana, la app se queda en la bandeja.",
    unload: "Liberar memoria al ocultar",
    unload_d: "Después, el panel tarda un momento en volver a cargarse.",
    unload_0: "Al momento",
    unload_60: "Tras 1 minuto",
    unload_600: "Tras 10 minutos",
    unload_never: "Nunca",
    hotkey: "Atajo de teclado",
    hotkey_d: "Muestra u oculta la ventana desde cualquier aplicación.",
    hotkey_press: "Pulsa las teclas…",
    hotkey_none: "Definir atajo",
    hotkey_clear: "Quitar atajo",
    hotkey_bad: "Combina Ctrl o Alt con una letra, un número o una tecla de función.",
    start_min: "Iniciar en la bandeja",
    start_min_d: "La ventana queda oculta hasta que la abras.",
    system: "Windows",
    autostart: "Iniciar con Windows",
    notifications: "Notificaciones de Home Assistant",
    notifications_d: "Se muestran como notificaciones de Windows. Añade este PC como dispositivo en Home Assistant.",
    language: "Idioma",
    lang_auto: "Igual que Windows",
    about: "Acerca de",
    about_text: "Código abierto con licencia MIT. Proyecto independiente, no afiliado a Home Assistant.",
    repo: "Ver el código en GitHub",
    saved: "Guardado",
  },
};

const MAX_FAVOURITES = 15;
const MAX_RESULTS = 50;
const $ = (id) => document.getElementById(id);
const send = (cmd, data) => window.ipc.postMessage(JSON.stringify({ cmd, ...data }));
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);

let state = null;
let language = "en";
let view = null; // "setup" | "settings"

/* Text. Elements remember their message so a language change can redraw them. */

const messages = new Map();

function t(key, vars = {}) {
  return TEXT[language][key].replace(/\{(\w+)\}/g, (_, name) => String(vars[name] ?? ""));
}

function say(element, key, vars) {
  if (key) messages.set(element, [key, vars]);
  else messages.delete(element);
  const text = key ? t(key, vars) : "";
  if (element.textContent !== text) element.textContent = text;
  if (element.classList.contains("error")) element.hidden = !key;
}

function setLanguage(next) {
  const chosen = next === "es" ? "es" : "en";
  if (chosen === document.documentElement.lang && view) return;
  language = chosen;
  document.documentElement.lang = language;
  for (const [element, [key, vars]] of messages) element.textContent = t(key, vars);
}

let toastTimer;
function toast(key, vars) {
  say($("toast"), key, vars);
  $("toast").classList.add("show");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => {
    $("toast").classList.remove("show");
    say($("toast"), null);
  }, 1800);
}

/* Saving. One request at a time, so every reply belongs to a known setting. */

const SAVE_TIMEOUT = 6000;
const queue = new Map(); // setting -> { value, message }
let saving = null;

function current(key) {
  if (queue.has(key)) return queue.get(key).value;
  if (saving?.key === key) return saving.value;
  return state.settings[key];
}

function save(key, value, message = ["saved"]) {
  say($("err-" + key), null);
  queue.set(key, { value, message });
  saveNext();
  renderSettings();
}

function saveNext() {
  while (!saving && queue.size) {
    const [key, { value, message }] = queue.entries().next().value;
    queue.delete(key);
    if (same(value, state.settings[key])) continue;
    saving = { key, value, message, timer: setTimeout(() => saveFailed("save_failed"), SAVE_TIMEOUT) };
    send("save", { settings: { [key]: value } });
  }
}

function saveFailed(code) {
  const { key, timer } = saving;
  clearTimeout(timer);
  saving = null;
  queue.delete(key);
  say($("err-" + key), "e_" + code);
  saveNext();
  renderSettings();
}

function checkSaved() {
  if (!saving || !same(saving.value, state.settings[saving.key])) return;
  clearTimeout(saving.timer);
  toast(...saving.message);
  saving = null;
  saveNext();
}

/* Discovery */

let discoverTimer;
let instances = [];

function discover() {
  instances = [];
  renderInstances();
  say($("found-status"), "searching");
  $("search-again").hidden = true;
  clearTimeout(discoverTimer);
  discoverTimer = setTimeout(() => discovered([]), 20000);
  send("discover");
}

function discovered(found) {
  clearTimeout(discoverTimer);
  instances = found;
  say($("found-status"), found.length ? "found_status" : "none_found");
  $("search-again").hidden = false;
  renderInstances();
}

// Names come from the network: always text nodes, isolated so they cannot reorder what surrounds them.
function labelled(name, detail) {
  const box = document.createElement("div");
  for (const [className, text] of [["name", name], ["sub", detail]]) {
    if (!text) continue;
    const line = document.createElement("bdi");
    line.className = className;
    line.textContent = text;
    line.title = text;
    box.append(line);
  }
  return box;
}

function renderInstances() {
  $("found").replaceChildren(...instances.map((instance) => {
    const address = instance.internal_url || instance.url;
    const button = document.createElement("button");
    button.type = "button";
    button.setAttribute("aria-pressed", "false");
    button.append(labelled(instance.name || address, address));
    button.addEventListener("click", () => {
      // The announced external address is not used: anyone on the network could
      // announce one, and it would receive the account token.
      fillForm(address, null);
      for (const other of $("found").querySelectorAll("button")) other.setAttribute("aria-pressed", String(other === button));
      $("connect").focus();
    });
    const item = document.createElement("li");
    item.append(button);
    return item;
  }));
}

/* Address form, shared by first run and "Change addresses" */

const PROBE_TIMEOUT = 20000;
const OPEN_TIMEOUT = 20000;
let probing = null;
let attempt = 0; // bumping it abandons the running attempt
let opening = null; // timer between "connect" and the app leaving this page
let formBusy = false;
let acceptUnreachable = false;

function fillForm(internal, external) {
  stopOpening();
  resetForm();
  $("internal").value = internal || "";
  $("external").value = external || "";
  $("external-details").open = Boolean(external);
}

function resetForm() {
  attempt++;
  probing?.(null);
  send("cancel_connect");
  acceptUnreachable = false;
  for (const name of ["internal", "external"]) fieldError(name, null);
  say($("form-error"), null);
  setFormBusy(null);
}

function fieldError(name, key) {
  say($(name + "-error"), key);
  if (key && key !== "e_network_other") $(name).setAttribute("aria-invalid", "true");
  else $(name).removeAttribute("aria-invalid");
  if (key && name === "external") $("external-details").open = true;
}

function setFormBusy(key) {
  formBusy = Boolean(key);
  $("connect").setAttribute("aria-disabled", String(formBusy)); // keeps focus, unlike disabled
  say($("connect"), key || (acceptUnreachable ? "connect_anyway" : "connect"));
}

function hostOf(address) {
  try {
    return new URL(/^[a-z][a-z\d+.-]*:\/\//i.test(address) ? address : "http://" + address).hostname;
  } catch {
    return address;
  }
}

function probe(url) {
  return new Promise((resolve) => {
    const finish = (result) => {
      clearTimeout(timer);
      probing = null;
      resolve(result);
    };
    const timer = setTimeout(() => finish({ ok: false, error: "network" }), PROBE_TIMEOUT);
    probing = (message) => {
      // Skip late replies to an address that has been edited since.
      if (!message || hostOf(String(message.url)) === hostOf(url)) finish(message);
    };
    send("probe", { url });
  });
}

async function submitAddresses(event) {
  event.preventDefault();
  if (formBusy) return;
  const accepted = acceptUnreachable;
  const addresses = { internal: $("internal").value.trim(), external: $("external").value.trim() };
  resetForm();
  const names = Object.keys(addresses).filter((name) => addresses[name]);
  if (!names.length) {
    fieldError("internal", "e_required");
    $("internal").focus();
    return;
  }
  if (!accepted) {
    const id = attempt;
    const failures = {};
    setFormBusy("checking");
    for (const name of names) {
      const result = await probe(addresses[name]);
      if (id !== attempt) return;
      if (!result.ok) failures[name] = TEXT.en["e_" + result.error] ? result.error : "network";
    }
    const failed = Object.keys(failures);
    if (failed.length) {
      // At home the away address may be unreachable, and the other way round: one that answers is enough.
      acceptUnreachable = failed.length < names.length && failures[failed[0]] === "network";
      for (const name of failed) fieldError(name, acceptUnreachable ? "e_network_other" : "e_" + failures[name]);
      setFormBusy(null);
      if (!acceptUnreachable) $(failed[0]).focus();
      return;
    }
  }
  setFormBusy("opening");
  connect(addresses.internal || null, addresses.external || null);
}

function connect(internal_url, external_url) {
  say($("conn-error"), null);
  stopOpening();
  opening = setTimeout(() => connectFailed("network"), OPEN_TIMEOUT);
  // Signing in leaves this page. If it fails, the form comes back as it was.
  sessionStorage.setItem("tried", JSON.stringify({ internal_url, external_url }));
  send("connect", { internal_url, external_url });
}

function stopOpening() {
  clearTimeout(opening);
  opening = null;
}

function connectFailed(code) {
  stopOpening();
  const known = { network: "e_network_conn", invalid_url: "e_invalid_url", not_home_assistant: "e_not_home_assistant", auth: "e_auth", revoke_failed: "e_revoke_failed" };
  const key = known[code] || "e_generic";
  if (view === "setup" || !$("edit-slot").hidden) {
    resetForm();
    say($("form-error"), key);
  } else {
    say($("conn-error"), key);
  }
  if (view === "settings") renderConnection();
}

function openEditor(open) {
  $("edit-slot").hidden = !open;
  $("conn-view").hidden = open;
  if (!open) return;
  $("edit-slot").append($("address-form"));
  $("address-form").hidden = false;
  $("form-cancel").hidden = false;
  say($("internal-label"), "home_address");
  fillForm(state.settings.internal_url, state.settings.external_url);
}

/* Views */

function receiveState(next) {
  const previous = state;
  state = next;
  const { status, error } = state.connection;
  const statusChanged = status !== previous?.connection.status;
  setLanguage(state.language);
  document.documentElement.dataset.status = status;
  if (statusChanged && status !== "connecting" && opening) {
    stopOpening();
    setFormBusy(null);
  }
  checkSaved();

  const configured = Boolean(state.settings.internal_url || state.settings.external_url);
  const nextView = status === "none" || (status === "connecting" && (view === "setup" || !configured)) ? "setup" : "settings";
  if (nextView === "setup") {
    say($("setup-title"), configured ? "sign_in_title" : "welcome");
    say($("setup-lead"), configured ? "sign_in_lead" : "welcome_lead");
  }
  if (nextView !== view) enterView(nextView);

  if (status !== "connected") {
    // Keep the names already loaded: they still label the favourites while offline.
    clearTimeout(entitiesTimer);
    entitiesState = "idle";
  } else if (entitiesState === "idle") {
    loadEntities();
  }
  if (statusChanged || error !== previous?.connection.error) {
    // "Offline" already says as much as a network error.
    if (error && !(status === "offline" && error === "network")) connectFailed(error);
    else say($("conn-error"), null);
  }
  renderSettings();
}

function enterView(next) {
  view = next;
  $("setup").hidden = next !== "setup";
  $("settings").hidden = next !== "settings";
  window.scrollTo(0, 0);
  if (next === "setup") {
    confirmSignOut(false);
    openEditor(false);
    $("setup-slot").append($("address-form"));
    $("address-form").hidden = false;
    $("form-cancel").hidden = true;
    say($("internal-label"), "address");
    const { internal_url, external_url } = state.settings;
    const tried = JSON.parse(sessionStorage.getItem("tried") || "{}");
    if (internal_url || external_url) fillForm(internal_url, external_url);
    else fillForm(tried.internal_url, tried.external_url);
    discover();
  }
}

function renderSettings() {
  if (view !== "settings") return;
  renderConnection();
  for (const control of document.querySelectorAll("[data-setting]")) {
    const value = current(control.id);
    if (control.type === "checkbox") control.checked = value;
    else control.value = value === null ? "never" : String(value);
  }
  renderHotkey();
  renderFavourites();
  $("version").textContent = "home-rust " + state.app_version;
}

function renderConnection() {
  const { status, base, ha_version } = state.connection;
  say($("conn-title"), "s_" + status);
  if (status === "connected") say($("conn-text"), "version_ha", { v: ha_version, base });
  else say($("conn-text"), status === "connecting" ? null : "s_" + status + "_d");
  $("open-home").hidden = status !== "connected";

  const action = { offline: "retry", signed_out: "sign_in_again" }[status];
  // The address form has its own button.
  $("conn-action").hidden = !action || !$("edit-slot").hidden;
  $("conn-action").setAttribute("aria-disabled", String(Boolean(opening)));
  if (action) say($("conn-action"), opening ? "opening" : action);
  $("sign-out").hidden = status === "signed_out";

  for (const name of ["internal", "external"]) {
    const url = state.settings[name + "_url"];
    const cell = $(name + "-value");
    say(cell, url ? null : "not_set");
    if (url) cell.textContent = url;
  }
}

function confirmSignOut(open) {
  $("sign-out-confirm").hidden = !open;
  $("conn-buttons").hidden = open;
}

/* Favourites */

const ICONS = { up: "M8 13V3M4 7l4-4 4 4", down: "M8 3v10M4 9l4 4 4-4", remove: "M4 4l8 8M12 4l-8 8" };
let entities = [];
let entityNames = new Map();
let entitiesState = "idle"; // idle | loading | ready | failed
let entitiesTimer;
let drawnFavourites = "";
let matches = [];
let active = -1;

const nameOf = (id) => entityNames.get(id) || id;
const fold = (text) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

function loadEntities() {
  entitiesState = "loading";
  clearTimeout(entitiesTimer);
  entitiesTimer = setTimeout(() => receiveEntities({ error: "network" }), 20000);
  send("list_entities");
}

function receiveEntities({ items, error }) {
  if (entitiesState !== "loading") return;
  clearTimeout(entitiesTimer);
  entitiesState = error ? "failed" : "ready";
  if (!error) {
    entities = (items || []).map((item) => ({ ...item, haystack: fold(item.name + " " + item.entity_id) }));
    entityNames = new Map(entities.map((item) => [item.entity_id, item.name]));
  }
  renderSettings();
  if (!error && document.activeElement === $("fav-search")) openResults();
}

function iconButton(action, name, disabled) {
  const button = document.createElement("button");
  button.type = "button";
  button.className = "icon";
  button.dataset.action = action;
  button.disabled = disabled;
  button.title = t(action, { name });
  button.setAttribute("aria-label", button.title);
  const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
  svg.setAttribute("viewBox", "0 0 16 16");
  svg.setAttribute("aria-hidden", "true");
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", ICONS[action]);
  svg.append(path);
  button.append(svg);
  return button;
}

function renderFavourites() {
  const favourites = current("favorites");
  const connected = state.connection.status === "connected";
  const full = favourites.length >= MAX_FAVOURITES;
  let note = "fav_count";
  if (!connected) note = "fav_offline";
  else if (full) note = "fav_full";
  else if (entitiesState === "loading") note = "fav_loading";
  else if (entitiesState === "failed") note = "fav_failed";
  else if (!entities.length) note = "fav_empty";
  say($("fav-note"), note, { n: favourites.length, max: MAX_FAVOURITES });

  const drawing = JSON.stringify([language, favourites.map((id) => [id, nameOf(id)])]);
  const changed = drawing !== drawnFavourites;
  drawnFavourites = drawing;
  const focused = changed && $("fav-list").contains(document.activeElement) ? document.activeElement : null;
  const focusedRow = focused?.closest("li");
  const focusedIndex = [...$("fav-list").children].indexOf(focusedRow);

  if (changed) {
    $("fav-list").replaceChildren(...favourites.map((id, index) => {
      const name = nameOf(id);
      const item = document.createElement("li");
      item.dataset.id = id;
      item.append(
        labelled(name, name === id ? "" : id),
        iconButton("up", name, index === 0),
        iconButton("down", name, index === favourites.length - 1),
        iconButton("remove", name, false),
      );
      return item;
    }));
  }
  const rows = [...$("fav-list").children];
  if (focused) {
    const row = rows.find((item) => item.dataset.id === focusedRow.dataset.id);
    const target = row
      ? row.querySelector(`[data-action="${focused.dataset.action}"]:enabled`) || row.querySelector("button:enabled")
      : rows[Math.min(focusedIndex, rows.length - 1)]?.querySelector('[data-action="remove"]');
    (target || $("fav-search")).focus();
  }

  const disabled = !connected || full;
  if (disabled) {
    if (full && document.activeElement === $("fav-search")) rows.at(-1).querySelector('[data-action="remove"]').focus();
    closeResults();
  }
  $("fav-search").disabled = disabled;
}

function editFavourites(event) {
  const button = event.target.closest("button");
  if (!button) return;
  const id = button.closest("li").dataset.id;
  const list = [...current("favorites")];
  const from = list.indexOf(id);
  list.splice(from, 1);
  if (button.dataset.action === "remove") {
    save("favorites", list, ["fav_removed", { name: nameOf(id) }]);
    return;
  }
  const to = from + (button.dataset.action === "up" ? -1 : 1);
  list.splice(to, 0, id);
  save("favorites", list, ["fav_moved", { name: nameOf(id), n: to + 1 }]);
}

function openResults() {
  if ($("fav-search").disabled) return;
  if (entitiesState === "failed") loadEntities();
  if (entitiesState !== "ready" || !entities.length) {
    renderFavourites();
    return;
  }
  const chosen = new Set(current("favorites"));
  const words = fold($("fav-search").value).split(/\s+/).filter(Boolean);
  const all = entities.filter((item) => !chosen.has(item.entity_id) && words.every((word) => item.haystack.includes(word)));
  matches = all.slice(0, MAX_RESULTS);
  $("fav-results").replaceChildren(...matches.map((item, index) => {
    const option = document.createElement("li");
    option.id = "fav-option-" + index;
    option.setAttribute("role", "option");
    option.append(labelled(item.name, item.entity_id));
    return option;
  }));
  $("fav-more").hidden = all.length > 0 && all.length === matches.length;
  say($("fav-more"), all.length ? "fav_more" : "fav_no_match", { n: all.length - matches.length });
  $("fav-popup").hidden = false;
  $("fav-search").setAttribute("aria-expanded", "true");
  setActive(words.length && matches.length ? 0 : -1);
}

function closeResults() {
  $("fav-popup").hidden = true;
  $("fav-search").setAttribute("aria-expanded", "false");
  setActive(-1);
}

function setActive(index) {
  active = index;
  [...$("fav-results").children].forEach((option, i) => option.setAttribute("aria-selected", String(i === index)));
  const option = $("fav-results").children[index];
  if (option) {
    $("fav-search").setAttribute("aria-activedescendant", option.id);
    option.scrollIntoView({ block: "nearest" });
  } else {
    $("fav-search").removeAttribute("aria-activedescendant");
  }
}

function addFavourite(index) {
  const item = matches[index];
  const list = current("favorites");
  if (!item || list.includes(item.entity_id) || list.length >= MAX_FAVOURITES) return;
  $("fav-search").value = "";
  save("favorites", [...list, item.entity_id], ["fav_added", { name: item.name }]);
  openResults();
}

function searchKey(event) {
  const open = !$("fav-popup").hidden;
  if (event.key === "ArrowDown" || event.key === "ArrowUp") {
    event.preventDefault();
    if (!open) openResults();
    if (!matches.length || $("fav-popup").hidden) return;
    const step = event.key === "ArrowDown" ? 1 : -1;
    if (active < 0) setActive(step > 0 ? 0 : matches.length - 1);
    else setActive((active + step + matches.length) % matches.length);
  } else if (event.key === "Enter" && open) {
    event.preventDefault();
    addFavourite(active);
  } else if (event.key === "Escape" && open) {
    event.preventDefault();
    closeResults();
  }
}

/* Shortcut recorder */

let recording = false;
const NAMED_KEYS = {
  32: "Space", 33: "PageUp", 34: "PageDown", 35: "End", 36: "Home",
  37: "Left", 38: "Up", 39: "Right", 40: "Down", 45: "Insert", 46: "Delete",
};

// keyCode is the Windows virtual key, which is what a global shortcut is registered with.
// event.key is no use here: Ctrl+Alt is AltGr on many layouts and yields symbols.
function keyName(code) {
  if ((code >= 48 && code <= 57) || (code >= 65 && code <= 90)) return String.fromCharCode(code);
  if (code >= 112 && code <= 135) return "F" + (code - 111);
  return NAMED_KEYS[code];
}

function setRecording(on) {
  recording = on;
  renderHotkey();
}

function renderHotkey() {
  const hotkey = current("hotkey");
  const button = $("hotkey");
  button.classList.toggle("recording", recording);
  if (recording || !hotkey) {
    say(button, recording ? "hotkey_press" : "hotkey_none");
  } else {
    say(button, null);
    button.textContent = hotkey;
  }
  $("hotkey-clear").hidden = !hotkey || recording;
}

function recordKey(event) {
  if (!recording) return;
  if (event.key === "Tab" && !event.ctrlKey && !event.altKey) return; // leaving the button cancels
  event.preventDefault();
  if (event.repeat || ["Control", "Alt", "AltGraph", "Shift", "Meta"].includes(event.key)) return;
  if (event.key === "Escape" && !event.ctrlKey && !event.altKey) {
    say($("err-hotkey"), null);
    setRecording(false);
    return;
  }
  const key = keyName(event.keyCode);
  if (!key || event.metaKey || !(event.ctrlKey || event.altKey)) {
    say($("err-hotkey"), "hotkey_bad");
    return;
  }
  recording = false;
  save("hotkey", [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && "Shift", key].filter(Boolean).join("+"));
}

/* Messages from the app */

window.homeRust = {
  receive(message) {
    switch (message.type) {
      case "state":
        receiveState(message);
        break;
      case "discovered":
        discovered(message.instances || []);
        break;
      case "probe":
        probing?.(message);
        break;
      case "entities":
        receiveEntities(message);
        break;
      case "error":
        if (!state) break;
        if (message.code === "hotkey_in_use" && saving?.key !== "hotkey") say($("err-hotkey"), "e_hotkey_in_use");
        else if (saving && ["save_failed", "hotkey_in_use"].includes(message.code)) saveFailed(message.code);
        else connectFailed(message.code);
        break;
    }
  },
};

for (const element of document.querySelectorAll("[data-t]")) messages.set(element, [element.dataset.t]);

$("search-again").addEventListener("click", () => {
  discover();
  $("internal").focus();
});
$("address-form").addEventListener("submit", submitAddresses);
$("address-form").addEventListener("input", () => {
  stopOpening();
  resetForm();
  for (const button of $("found").querySelectorAll("button")) button.setAttribute("aria-pressed", "false");
});
$("form-cancel").addEventListener("click", () => {
  stopOpening();
  resetForm();
  openEditor(false);
  renderConnection();
  $("change").focus();
});
$("open-home").addEventListener("click", () => send("open_home"));
$("open-repo").addEventListener("click", () => send("open_repo"));
$("conn-action").addEventListener("click", () => {
  if (opening) return;
  connect(state.settings.internal_url, state.settings.external_url);
  renderConnection();
});
$("change").addEventListener("click", () => {
  openEditor(true);
  renderConnection();
  $("internal").focus();
});
$("sign-out").addEventListener("click", () => {
  confirmSignOut(true);
  $("sign-out-no").focus();
});

function cancelSignOut() {
  confirmSignOut(false);
  $("sign-out").focus();
}
$("sign-out-no").addEventListener("click", cancelSignOut);
$("sign-out-confirm").addEventListener("keydown", (event) => {
  if (event.key === "Escape") cancelSignOut();
});
$("sign-out-yes").addEventListener("click", () => {
  cancelSignOut();
  sessionStorage.removeItem("tried");
  send("sign_out");
});

for (const control of document.querySelectorAll("[data-setting]")) {
  control.addEventListener("change", () => {
    let value = control.type === "checkbox" ? control.checked : control.value;
    if (control.id === "unload_after_secs") value = value === "never" ? null : Number(value);
    save(control.id, value);
  });
}

$("fav-list").addEventListener("click", editFavourites);
$("fav-search").addEventListener("focus", openResults);
$("fav-search").addEventListener("click", openResults);
$("fav-search").addEventListener("input", openResults);
$("fav-search").addEventListener("blur", closeResults);
$("fav-search").addEventListener("keydown", searchKey);
$("fav-popup").addEventListener("mousedown", (event) => event.preventDefault()); // keep focus in the search box
$("fav-results").addEventListener("click", (event) => {
  const option = event.target.closest("li");
  if (option) addFavourite([...$("fav-results").children].indexOf(option));
});

$("hotkey").addEventListener("click", () => {
  if (recording) return;
  say($("err-hotkey"), null);
  setRecording(true);
});
$("hotkey").addEventListener("keydown", recordKey);
$("hotkey").addEventListener("blur", () => {
  if (recording) setRecording(false);
});
$("hotkey-clear").addEventListener("click", () => {
  save("hotkey", "");
  $("hotkey").focus();
});

send("ready");
