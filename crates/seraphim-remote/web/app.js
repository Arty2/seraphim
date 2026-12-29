// The remote's page: joining, the link to the PC, Watch (one screen) and Control (the
// Show panel's timer and the soundboard). The PC holds the show; this only draws the
// state it's sent and asks for changes, as seraphim-cli does.

import * as debug from "./debug.js";
import { draw } from "./draw.js";
import { Desktop } from "./live.js";
import { RATES, Thumbs, within } from "./thumbs.js";
import { drawCode, qr } from "./qr.js";
import { Sharing, canCamera, canScreen } from "./share.js";
import { Player, dressStage } from "./video.js";
import {
  canTakeOff, countsDown, cuts, face, has, length, parseAspect, parseTyped, playedAt, preview,
  running, SECTIONS,
} from "./face.js";

/** Three of the server's pings (serve.rs, PING) with no word: the link is lost. */
const QUIET_MS = 16000;
const RETRY_MS = 1500;
/** How often a device that was disconnected on the PC asks whether it's let in again. */
const BLOCKED_RETRY_MS = 5000;
/** How long Reveal shows, and its tone: an A, short. */
const REVEAL_MS = 2500;
const TONE_HZ = 880;
const TONE_SECS = 0.35;
const TONE_GAIN = 0.4;
const CLOCK_EVERY_MS = 60000;
const CLOCK_SAMPLES = 5;
const HOLD_MS = 500;
const PICTURE_RETRY_MS = 3000;
/** settings.rs, IMAGE_SCALE. */
const SIZES = [10, 1000];
/** video.rs, SEEK_STEP and SEEK_STEP_BIG. */
const SEEK_STEPS_MS = [5000, 30000];
const VOLUMES = [0, 5, 15, 25, 35, 45, 55, 65, 75, 85, 95, 100];
/** After a seek, until the player tells its new place. */
const SEEK_SETTLES_MS = 1500;
/** After a size was asked for, until the PC has told it. */
const SIZE_SETTLES_MS = 1500;
/** show.rs, MASK_PRESETS. */
const SHAPES = [[16, 9], [4, 3], [239, 100], [1, 1]];
/** ClockMode::DEFAULT_COUNTDOWN, what Start makes with no timer. */
const DEFAULT_COUNTDOWN = { kind: "minutes", secs: 900 };
/** control.rs, VERSION. */
const REQUEST_VERSION = 1;

const $ = (id) => document.getElementById(id);
const all = (q, from = document) => [...from.querySelectorAll(q)];
const body = document.body;

let words = {};
const t = (id) => words[id] ?? id;

let me = null;
let show = null;
/** The PC's clock less this device's, ms. */
let offset = 0;
/** It was measured. */
let clocked = false;
/** The screen this Control device works on: its own choice, not the PC's. */
let chosen = null;
/** Each screen's last countdown, for Timer after the stopwatch. */
const lastCountdown = new Map();

// --- Talking to the PC ----------------------------------------------------------------

async function post(path, data) {
  const r = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(data),
    signal: within(QUIET_MS),
  });
  return { status: r.status, data: await r.json().catch(() => ({})) };
}

/** Sends a request in seraphim-cli's format; says so when it couldn't be done, and returns
    whether it was. */
async function ask(request) {
  try {
    const { status, data } = await post("/do", { version: REQUEST_VERSION, ...request });
    if (status === 401) start();
    else if (!data.ok) toast(t("remote-failed"));
    return data.ok === true;
  } catch {
    lose();
    return false;
  }
}

const target = (key = chosen) => (/^\d+$/.test(key) ? { number: Number(key) } : { id: key });
const timer = (what, on = target()) => ask({ command: "timer", target: on, timer: what, hold: true });

let events = null;
let quiet = 0;
let retry = 0;
let starts = 0;
/** The PIN a link brought, until it's known whether this device needs one. */
let linked = null;
/** For Debug: the last word from the PC, a round trip to it, how often this joined, and when
    the link was last lost. */
let heardAt = 0;
let trip = 0;
let joined = 0;
let lostAt = null;
/** And why the last try failed. */
let failed = null;

function heard() {
  heardAt = performance.now();
  clearTimeout(quiet);
  quiet = setTimeout(lose, QUIET_MS);
}

/** The link is gone: keep what's drawn (the timer goes on), try again. */
function lose() {
  events?.close();
  events = null;
  clearTimeout(quiet);
  clearTimeout(retry);
  sharing.lost();
  body.dataset.view ||= "away";
  // That one says so itself.
  if (body.dataset.view !== "away") {
    if (show && !body.classList.contains("lost")) lostAt = debug.stamp();
    body.classList.add("lost");
  }
  retry = setTimeout(start, RETRY_MS);
}

/** Joined already? Then the events; else the PIN, a link's if there's one: one opened
    again may hold an old PIN, which mustn't count as a wrong try. */
async function start() {
  clearTimeout(retry);
  // Asked for again meanwhile (the page shown, a link opened): only the last counts.
  const run = ++starts;
  let status;
  try {
    ({ status } = await fetch("/me", { signal: within(QUIET_MS) }));
  } catch (e) {
    status = 0;
    failed = `${debug.stamp()} ${e.message}`;
  }
  if (run !== starts) return;
  answers = status !== 0;
  if (status === 403) return blocked();
  if (status !== 200 && status !== 401) {
    if (status) failed = `${debug.stamp()} answered ${status}`;
    return lose();
  }
  const pin = linked;
  linked = null;
  if (status === 401) return pin ? join(pin) : askPin();
  events?.close();
  events = new EventSource("/events");
  joined += 1;
  // The PC may be on another network now.
  if (debugAt()) askNetwork();
  events.onerror = lose;
  heard();
  events.addEventListener("ping", heard);
  events.addEventListener("gone", (e) => {
    events.close();
    events = null;
    clearTimeout(quiet);
    if (JSON.parse(e.data).blocked) blocked();
    else askPin();
  });
  events.addEventListener("state", (e) => {
    heard();
    body.classList.remove("lost");
    const named = new Set();
    const next = JSON.parse(e.data, (k, v) => {
      if (k === "picture" || k === "pattern_picture") named.add(v);
      return v;
    });
    keepPictures(named);
    // Counted from 0 again when Seraphim restarts: fewer isn't a flash.
    const asked = me && next.me.flash > me.flash;
    const first = !show;
    if (me && me.role !== next.me.role) leaveRole();
    me = next.me;
    show = next.show;
    sharing.place(me.layout);
    tellClock();
    if (asked) reveal();
    body.dataset.view = me.role;
    paint(show.colors);
    update();
    // Open since the PIN: there's more to say now.
    if (first && debugAt()) openDebug();
  });
  setClock();
}

/** The PC's time zone, or this device's while it isn't told. */
const zoneSecs = () => show?.utc_offset_secs ?? -new Date().getTimezoneOffset() * 60;
const tellClock = () => { debug.clock.ahead = offset + zoneSecs() * 1000; };
tellClock();
/** Measures the PC's clock: of a few round trips, the quickest tells it best. */
async function setClock() {
  let best = Infinity;
  try {
    for (let i = 0; i < CLOCK_SAMPLES; i += 1) {
      const from = performance.now();
      const r = await fetch("/time", { signal: within(QUIET_MS) });
      if (!r.ok) return;
      const { ms } = await r.json();
      const took = performance.now() - from;
      if (took < best) {
        best = took;
        trip = took;
        offset = ms + took / 2 - Date.now();
        clocked = true;
        tellClock();
      }
    }
  } catch {
    return; // The events say when the link is lost.
  }
  tick();
}
setInterval(() => events && setClock(), CLOCK_EVERY_MS);

document.addEventListener("visibilitychange", () => {
  if (document.visibilityState !== "visible") return;
  if (events) setClock();
  else if (body.dataset.view && body.dataset.view !== "pin") start();
  keepAwake();
});

// --- The PIN --------------------------------------------------------------------------

let waiting = 0;

/** The PC gave this device another role: its page starts afresh, as if it had just joined
    with that one, with nothing left running or drawn of the last. */
function leaveRole() {
  sharing.stop(false);
  for (const where of Object.keys(players)) rest(where);
  for (const svg of all("#watch svg")) {
    svg.still = null;
    svg.replaceChildren();
  }
  forgetControl();
  // Only a mirrored picture has the button to leave it again.
  if (document.fullscreenElement) document.exitFullscreen().catch(() => {});
  body.classList.remove("touched");
}

/** A device that no longer controls keeps nothing of what only that is told, in hidden parts
    of the page either: names, tiles, pictures, and what was typed. */
function forgetControl() {
  for (const e of all("[data-drawn]")) {
    delete e.dataset.drawn;
    e.replaceChildren();
  }
  leaveScreen();
  $("sound-menu").replaceChildren();
  for (const svg of all("#control svg")) {
    if (svg.still) {
      svg.still = null;
      svg.replaceChildren();
    }
  }
  all("#debug-tab .debug-lines").forEach((e) => e.replaceChildren());
  chosen = null;
  lastCountdown.clear();
  for (const d of all("dialog[open]")) d.close();
}

/** Nothing of the show stays on a device that's out. */
function forgetShow() {
  // One may quote what it was sent.
  if (show) debug.errors.length = 0;
  me = null;
  show = null;
  sharing.stop(false);
  network = null;
  letSleep();
  tellClock();
  for (const lines of all(".debug-lines")) lines.replaceChildren();
  $("debug-qr").width = 0;
  coded = -Infinity;
  for (const where of Object.keys(players)) rest(where);
  keepPictures(new Set());
  for (const svg of all("svg")) {
    if (svg.still) {
      svg.still = null;
      svg.replaceChildren();
    }
  }
  forgetControl();
  for (const e of $("flash").children) e.textContent = "";
  $("flash").classList.remove("on");
  body.classList.remove("lost");
}

/** Disconnected on the PC: says so, and goes on by itself once it's let in. */
function blocked() {
  forgetShow();
  body.dataset.view = "blocked";
  clearTimeout(retry);
  retry = setTimeout(start, BLOCKED_RETRY_MS);
}

function askPin() {
  forgetShow();
  body.dataset.view = "pin";
  $("digits").value = "";
  $("wait").textContent = "";
  drawPin();
  focusPin();
}

/** The name was passed over, or a PIN tried: the PIN is next. */
let named = false;
/** The name first, as the PIN's last digit joins. Not away from a name being typed, nor under
    Debug: it would bring a phone's keyboard over it. */
function focusPin() {
  if (!$("debug-panel").hidden || document.activeElement === $("name")) return;
  $(named || $("name").value ? "digits" : "name").focus();
}

function drawPin() {
  const typed = $("digits").value;
  all(".digits span").forEach((s, i) => {
    s.textContent = typed[i] ?? "";
    s.classList.toggle("at", i === Math.min(typed.length, 3));
  });
}

function pinWait(secs) {
  clearInterval(waiting);
  const until = Date.now() + secs * 1000;
  const box = document.querySelector(".digits");
  const say = () => {
    const left = Math.ceil((until - Date.now()) / 1000);
    box.classList.toggle("wait", left > 0);
    $("digits").disabled = left > 0;
    $("wait").textContent = left > 0
      ? `${t("remote-wait")} ${Math.floor(left / 60)}:${String(left % 60).padStart(2, "0")}`
      : "";
    if (left <= 0) {
      clearInterval(waiting);
      if (body.dataset.view === "pin") focusPin();
    }
  };
  say();
  if (secs > 0) waiting = setInterval(say, 500);
}

async function join(pin) {
  let answer;
  named = true;
  try {
    // Without a name, the PC calls it by its browser.
    answer = await post("/join", { pin, name: $("name").value });
  } catch {
    askPin();
    $("wait").textContent = t("remote-lost");
    return;
  }
  if (answer.status === 200) {
    start();
    return;
  }
  if (answer.data.blocked) return blocked();
  if (body.dataset.view !== "pin") askPin();
  // The PIN was right, but Seraphim can't let another device in.
  if (answer.status === 503) {
    $("digits").value = "";
    drawPin();
    $("wait").textContent = t(answer.data.full ? "remote-full" : "remote-failed");
    return;
  }
  const box = document.querySelector(".digits");
  box.classList.add("bad");
  setTimeout(() => {
    box.classList.remove("bad");
    $("digits").value = "";
    drawPin();
    pinWait(answer.data.wait ?? 0);
  }, 700);
}

$("digits").addEventListener("input", () => {
  $("digits").value = $("digits").value.replace(/\D/g, "");
  drawPin();
  if ($("digits").value.length === 4) join($("digits").value);
});
$("name").addEventListener("keydown", (e) => {
  if (e.key !== "Enter" || e.isComposing) return;
  named = true;
  $("digits").focus();
});
document.querySelector(".digits").addEventListener("click", () => $("digits").focus());

/** The PIN a scanned link brings after #, taken out of the address at once so it isn't
    left in the history. */
function pinFromLink() {
  const m = /^#(\d{4})$/.exec(location.hash);
  if (location.hash) history.replaceState(null, "", "/");
  return m?.[1];
}
addEventListener("hashchange", () => {
  const pin = pinFromLink();
  if (!pin || show) return;
  linked = pin;
  start();
});

// --- Drawing --------------------------------------------------------------------------

/** The PC's own accent, Preview and Live colors, with black or white to write on them. */
function paint(colors) {
  for (const [name, color] of Object.entries(colors)) {
    const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
    const ink = r * 0.299 + g * 0.587 + b * 0.114 > 110 ? "#000" : "#fff";
    body.style.setProperty(`--${name}`, color);
    body.style.setProperty(`--${name}-ink`, ink);
  }
}

function now() {
  const unix = Math.floor((Date.now() + offset) / 1000);
  const local = (((unix + (show?.utc_offset_secs ?? 0)) % 86400) + 86400) % 86400;
  return { unix, local };
}

const PATTERNS = {
  color_bars: "pattern-bars", white: "pattern-white", black: "pattern-black",
  gray: "pattern-grey", grid: "pattern-grid", charuco: "pattern-charuco",
  sync: "pattern-sync", noise: "pattern-noise",
};
const drawWords = {
  get paused() { return t("show-paused"); },
  pattern: (name) => t(PATTERNS[name] ?? "pattern-extra"),
  media: (kind) => t(`remote-media-${kind}`),
  picture,
};

const pictures = new Map();

/** A still's address, once it's here; drawn again when it comes. Kept in the page only:
    nothing of the show stays on the device. */
function picture(id) {
  if (!id) return null;
  if (!pictures.has(id)) {
    pictures.set(id, null);
    fetch(`/picture/${id}`, { signal: within(QUIET_MS) }).then(async (r) => {
      if (!r.ok) throw new Error(r.status);
      const blob = await r.blob();
      // Dropped meanwhile, or here already from an earlier request.
      if (pictures.get(id) !== null) return;
      pictures.set(id, URL.createObjectURL(blob));
      if (show) update();
    }).catch(() => setTimeout(() => {
      // Asked for again meanwhile, it may be here.
      if (pictures.get(id) === null) pictures.delete(id);
      // The tiles ask for it again only when they're drawn.
      if (show) update();
    }, PICTURE_RETRY_MS));
  }
  return pictures.get(id);
}

/** Lets go of the stills not in `named`: a page left open for days would gather every
    one shown. */
function keepPictures(named) {
  for (const [id, url] of pictures) {
    if (named.has(id)) continue;
    pictures.delete(id);
    if (url) URL.revokeObjectURL(url);
  }
}

/** This device's camera or screen, on its way to the PC. */
const sharing = new Sharing($("share-video"), $("share-both"), () => drawSharing());
$("share-camera").onclick = () => sharing.camera();
$("share-screen").onclick = () => sharing.screen();
$("share-turn").onclick = () => sharing.turnCamera();
$("share-corner").onclick = () => sharing.toggleCorner();
$("share-stop").onclick = () => sharing.stop();
// Closed, or another page in its place: the PC needn't wait to find out.
addEventListener("pagehide", () => sharing.stop());
function drawSharing() {
  const on = !!sharing.what;
  const live = on && !!me?.live;
  $("share-video").hidden = !on;
  $("share-on").hidden = !on;
  $("share-choose").hidden = on;
  $("share").classList.toggle("live", live);
  $("share-camera").hidden = !canCamera();
  $("share-screen").hidden = !canScreen();
  for (const id of ["share-camera", "share-screen"]) $(id).disabled = sharing.asking;
  $("share-turn").hidden = !sharing.canTurn;
  $("share-both").hidden = !sharing.redrawn;
  // It goes on under it: as it is, a turned one would show beside it.
  $("share-video").classList.toggle("under", sharing.redrawn);
  $("share-corner").hidden = sharing.what !== "screen" || !canCamera();
  $("share-corner").disabled = sharing.asking;
  $("share-corner").setAttribute("aria-pressed", !!sharing.corner);
  $("share-corner").classList.toggle("on", !!sharing.corner);
  // Still picked on the PC from before: whoever shares is to know first.
  $("share-what").textContent = me?.live ? t("remote-share-shown") : "";
  $("share-what").hidden = !me?.live;
  const state = document.createElement("span");
  state.textContent = t(live ? "show-live" : "remote-share-ready");
  $("share-state").replaceChildren(state);
  const can = canCamera() || canScreen();
  const says = (trouble) => (trouble ? t(trouble === "failed" ? "remote-failed" : `remote-share-${trouble}`) : "");
  $("share-trouble").textContent = can ? says(sharing.trouble) : t("remote-share-cant");
  $("share-corner-trouble").textContent = says(sharing.cornerTrouble);
}

/** What a screen is called by: a display's number, a virtual screen's letter (V1 is A). */
function sign(key) {
  const remote = /^V(\d+)$/.exec(key);
  return remote ? String.fromCharCode(64 + Number(remote[1])) : key;
}
/** A screen's sign in its square, as on the PC. */
function badge(key) {
  const b = document.createElement("b");
  b.textContent = sign(key);
  b.classList.toggle("letter", key.startsWith("V"));
  return b;
}

/** The chosen screen, while it's one a device may have. */
const screen = () => show?.screens.find((s) => s.key === chosen && s.open);

/** Where the screen's video plays: full size on a Watch device, small and silent in a
    Control one's Live picture. */
const players = {
  watch: new Player($("watch-stage"), () => drawScreens()),
  live: new Player($("live-stage"), () => drawScreens()),
};
/** And where its desktop shows live, while nothing covers it. */
const desktops = {
  watch: new Desktop($("watch-stage"), () => drawScreens()),
  live: new Desktop($("live-stage"), () => drawScreens()),
};
// Turned, the stage goes by the page's size: it's no longer the stage's own.
new ResizeObserver(() => {
  if (me?.role === "watch") dressStage($("watch-stage"), $("watch"), show?.screens[0]);
}).observe($("watch"));
function rest(where) {
  players[where].stop();
  desktops[where].stop();
}

/** Where Debug is seen now: over a Watch device's picture, or the PIN and what else is there
    before one, or a Control one's own section (`where` its video and desktop play); null while
    it's neither. */
let debugSeen = false;
new IntersectionObserver((e) => {
  debugSeen = e[e.length - 1].isIntersecting;
  if (debugSeen) openDebug();
}).observe($("debug-tab"));
function debugAt(seen = debugSeen) {
  const of = (id) => ({ clock: document.querySelector(`#${id} .debug-clock`), lines: document.querySelector(`#${id} .debug-lines`) });
  if (me?.role !== "control") return $("debug-panel").hidden ? null : { where: "watch", s: show?.screens[0], ...of("debug-panel") };
  return seen ? { where: "live", s: screen(), ...of("debug-tab") } : null;
}

/** The network the PC is on, asked each time Debug opens or the link is back: only the PC
    knows, no browser tells a page. */
let network = null;
async function askNetwork() {
  // Only a device that's in is told.
  if (!show) return;
  try {
    const got = await fetch("/network", { signal: within(QUIET_MS) });
    const found = got.ok ? await got.json() : null;
    // Put out meanwhile, it's no longer for this device.
    network = show && found;
  } catch {
    network = null;
  }
}

/** Whether the PC answers at all, asked while Debug is open and nothing else would tell: on the
    PIN no events come. */
let answers = null;
let probed = -Infinity;
const PROBE_MS = 5000;
async function probe() {
  probed = performance.now();
  try {
    await fetch("/me", { signal: within(PROBE_MS) });
    trip = performance.now() - probed;
    answers = true;
  } catch (e) {
    answers = false;
    failed = `${debug.stamp()} ${e.message}`;
  }
}
const STATES = { pin: "waits for the PIN", blocked: "disconnected by the operator", away: "not connected since the page opened" };

/** Whether the page opens without the PC, or why not. */
let kept = "not yet";
/** Has the browser keep the page (worker.js). It takes a certificate it trusts: one whose warning
    was passed isn't enough for most. */
async function keepPage() {
  if (!navigator.serviceWorker) {
    kept = isSecureContext ? "no, the browser can't" : "no, not a secure page";
    return;
  }
  try {
    await navigator.serviceWorker.register("/worker.js");
    await navigator.serviceWorker.ready;
    kept = "yes";
  } catch (e) {
    kept = e.name === "SecurityError" ? "no, the browser doesn't trust the certificate" : `no, ${e.message}`;
  }
}
keepPage();

/** Debug's sections: what this device shows, over what link, and how its pictures come. */
function debugSections({ where, s }) {
  const l = s?.live;
  const shows = l && [
    l.clock && "timer", l.message && "message", l.media && l.media.kind, l.pattern && `pattern ${l.pattern}`, l.mask && "mask",
  ].filter(Boolean).join(", ");
  return [
    ["screen", s ? {
      name: sign(s.key),
      size: `${s.width} x ${s.height}`,
      "copy of": s.copy_of?.join(" x "),
      fit: s.fit ?? "fit",
      turned: s.turned_deg ? `${s.turned_deg} deg` : null,
      shows: s.blackout ? "black" : shows || "desktop",
    } : show && { name: "none" }],
    ["this device", {
      name: me?.name,
      role: me && ({ watch: "mirrors", share: "shares", control: "controls" })[me.role],
      ...debug.device(me?.address),
      "stays awake": debug.yes(lock && !lock.released),
    }],
    ["server", {
      address: location.origin,
      seraphim: me?.server,
      ...(network && debug.pcNetwork(network)),
      "secure page": !isSecureContext && "no",
    }],
    ["link", {
      state: STATES[body.dataset.view] ?? (body.classList.contains("lost") ? "lost" : "connected"),
      "server answers": !show && answers !== null && debug.yes(answers),
      "last heard": heardAt > 0 && `${((performance.now() - heardAt) / 1000).toFixed(0)} s ago`,
      connections: joined,
      "last lost": lostAt,
      "last failure": failed,
      "round trip": trip > 0 && `${Math.round(trip)} ms`,
      "clock difference": clocked ? `${Math.round(offset)} ms` : "not known, times are this device's",
      "works offline": kept,
      ...debug.network(),
    }],
    ["sharing", me?.role === "share" && sharing.debug()],
    ["desktop", show && me.role !== "share" && (s?.shows_itself ? { state: "none, this window is on it" } : desktops[where].debug())],
    ["video", show && me.role !== "share" && players[where].debug()],
    ["audio", show && players[where].debugSound(audio)],
    ["errors", Object.fromEntries(debug.errors.map((e, i) => [i + 1, e]))],
  ].filter(([, section]) => section);
}
function drawDebug() {
  const at = debugAt();
  if (!at) return;
  const add = (tag, text, ...inside) => {
    const e = document.createElement(tag);
    e.append(text, ...inside);
    return e;
  };
  at.lines.replaceChildren(...debugSections(at).flatMap(([name, section]) => {
    const lines = debug.known(section).map(([k, v]) => add("p", add("i", `${k}: `), v));
    return lines.length ? [add("div", add("dt", t(`remote-debug-${name.replace(" ", "-")}`)), add("dd", ...lines))] : [];
  }));
  if (at.where !== "watch") return;
  // Not before its button is pressed: it's much to work out.
  if ($("debug-panel").classList.contains("code") && performance.now() - coded >= CODE_EVERY_MS) drawDebugCode();
  fitDebug();
}
/** The overlay's letters as large as fit, down to a size still read up close: all of it is on
    one screen, the code too. */
const SMALLEST = 7;
/** To start from: larger on a TV, which is read from across the room. */
const largest = () => Math.max(20, Math.min(innerWidth, innerHeight) * 0.03);
let debugSize = largest();
function fitDebug() {
  const [panel, lines] = [$("debug-panel"), document.querySelector("#debug-panel .debug-lines")];
  const over = () => lines.scrollHeight > lines.clientHeight || lines.scrollWidth > lines.clientWidth;
  panel.style.fontSize = `${debugSize}px`;
  while (debugSize > SMALLEST && over()) {
    debugSize -= 0.5;
    panel.style.fontSize = `${debugSize}px`;
  }
}
addEventListener("resize", () => { debugSize = largest(); });
setInterval(showDebug, 500);
/** The PC's date, and its time to a tenth, running with every picture the page draws: next to
    another screen it shows how late this one is, and standing still that the page hangs. */
let clockRuns = 0;
function runClock() {
  const at = debugAt();
  clockRuns = at ? requestAnimationFrame(runClock) : 0;
  if (!at) return;
  const [date, time] = debug.pcTime().split("T");
  const [day, tenths] = at.clock.children;
  day.textContent = date;
  tenths.textContent = time.slice(0, 10);
}
/** All of it as text, to copy or for the QR code: the same words as on the screen. */
function debugText() {
  // Its button is pressed: it's seen, whether the page was told already or not.
  const at = debugAt(true);
  if (!at) return "";
  return debug.yaml([
    ["seraphim debug", `${debug.pcTime().slice(0, 16).replace("T", " ")} ${debug.zone(zoneSecs())}`],
    ...debugSections(at),
    ["user agent", navigator.userAgent],
  ]);
}
$("debug-copy").onclick = async () => {
  const text = debugText();
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    // Not every browser lets a page with Seraphim's own certificate do that.
    const box = document.createElement("textarea");
    box.value = text;
    body.append(box);
    box.select();
    const done = document.execCommand("copy");
    box.remove();
    if (!done) return toast(t("remote-failed"));
  }
  toast(t("copied"));
};
/** The code of it all, in their place. Drawn anew now and then only: one that
    changes is hard to read. */
const CODE_EVERY_MS = 10000;
let coded = -Infinity;
function drawDebugCode() {
  const rows = qr(debugText());
  coded = performance.now();
  // Too long for one: the lines stay.
  if (!rows) return showCode(false);
  drawCode($("debug-qr"), rows);
  $("debug-qr").hidden = false;
}
/** Debug opens: all of it anew. */
function openDebug() {
  coded = -Infinity;
  debugSize = largest();
  showDebug();
  askNetwork().then(() => {
    coded = -Infinity;
    showDebug();
  });
}
function showDebug() {
  if (body.dataset.view === "pin" && debugAt() && performance.now() - probed >= PROBE_MS) probe();
  drawDebug();
  if (!clockRuns) runClock();
}
debug.askHints();
addEventListener("error", (e) => debug.keepError(e.message));
addEventListener("unhandledrejection", (e) => debug.keepError(e.reason));
/** Shows the code, or hides it. */
function showCode(on) {
  $("debug-panel").classList.toggle("code", on);
  $("debug-code").setAttribute("aria-pressed", on);
  $("debug-code").classList.toggle("on", on);
}
$("debug-code").onclick = () => {
  showCode(!$("debug-panel").classList.contains("code"));
  openDebug();
};
$("debug").onclick = () => {
  const panel = $("debug-panel");
  panel.hidden = !panel.hidden;
  showCode(false);
  $("debug").setAttribute("aria-pressed", !panel.hidden);
  $("debug").classList.toggle("on", !panel.hidden);
  if (!panel.hidden) openDebug();
  else if (body.dataset.view === "pin") focusPin();
};

/** Draws what a screen shows, its video or its desktop moving behind it. */
function drawLive(where, s, at, desktop) {
  const player = players[where];
  const video = player.follow(s, s?.live.media, Date.now() + offset, show.panic);
  const plays = desktops[where].follow(s) || video;
  if (s) draw(player.svg, s, s.live, at, show.cues, drawWords, desktop, plays);
}

/** Watch's own: the note when its video can't play here, and the sound's button. */
function drawWatched(media) {
  const { player, button } = { player: players.watch, button: $("sound-here") };
  $("cant-play").hidden = !player.failed && !desktops.watch.failed;
  button.hidden = !player.shows;
  // Muted on the PC, it's silent whatever this device says.
  button.disabled = Boolean(media?.muted);
  const on = player.sound && !media?.muted;
  button.setAttribute("aria-pressed", on);
  button.querySelector("use").setAttribute("href", `/icons.svg#volume--${on ? "up" : "mute"}`);
}

function drawScreens() {
  if (!show) return;
  if (me.role === "share") {
    rest("watch");
    rest("live");
    return;
  }
  const at = now();
  if (me.role === "watch") {
    const s = show.screens[0];
    $("no-screen").hidden = Boolean(s);
    $("shows-itself").hidden = !s?.shows_itself;
    $("watch-screen").style.display = s ? "" : "none";
    rest("live");
    dressStage($("watch-stage"), $("watch"), s);
    drawLive("watch", s, at, "#000000");
    drawWatched(s?.live.media);
    return;
  }
  rest("watch");
  const s = screen();
  $("no-choice").hidden = Boolean(s);
  if (!s) return rest("live");
  const next = show.preview_on ? preview(s) : s.live;
  draw($("next-picture").firstElementChild, s, next, at, show.cues, drawWords, "#181818");
  drawLive("live", s, at, "#181818");
  drawLayout(at);
  drawTime(s, at);
  drawSeek(s.own.media);
}

/** The displays where they stand, where there's room for them: what each shows, its
    desktop as a still now and then (thumbs.js). */
function drawLayout(at) {
  if (!$("layout").offsetParent) return;
  for (const b of $("layout").children) {
    const s = show.screens.find((x) => x.key === b.dataset.key);
    if (!s?.open) continue;
    const url = s.desktop && thumbs.url(s.desktop);
    const img = b.querySelector("img");
    img.hidden = !url;
    if (url && img.getAttribute("src") !== url) img.src = url;
    draw(b.querySelector("svg"), s, s.live, at, show.cues, drawWords, "#181818", !!url);
  }
}

/** The most the layout grows to, px: a single display would fill the column. */
const LAYOUT_TALLEST = 300;
/** Places the displays, in parts of what they take up together; the virtual screens,
    which stand nowhere, are named under them. */
function placeLayout() {
  const key = [chosen, show.screens.map((s) => [s.key, s.name, s.open, s.at, s.width, s.height])];
  const button = (s) => {
    const b = document.createElement("button");
    b.dataset.key = s.key;
    b.setAttribute("aria-pressed", s.key === chosen);
    b.disabled = !s.open;
    b.onclick = () => choose(s.key);
    return b;
  };
  const placed = show.screens.filter((s) => s.at);
  rebuild("layout", key, () => {
    const left = Math.min(...placed.map((s) => s.at[0]));
    const top = Math.min(...placed.map((s) => s.at[1]));
    const w = Math.max(...placed.map((s) => s.at[0] + s.width)) - left;
    const h = Math.max(...placed.map((s) => s.at[1] + s.height)) - top;
    const box = $("layout").style;
    box.aspectRatio = placed.length ? `${w} / ${h}` : "";
    box.width = placed.length ? `min(100%, ${LAYOUT_TALLEST * w / h}px)` : "";
    return placed.map((s) => {
      const b = button(s);
      b.setAttribute("aria-label", s.name);
      b.innerHTML = "<img alt=\"\" hidden><svg class=\"screen\"></svg>";
      b.append(badge(s.key));
      const part = (n, of) => `${100 * n / of}%`;
      Object.assign(b.style, {
        left: part(s.at[0] - left, w), top: part(s.at[1] - top, h),
        width: part(s.width, w), height: part(s.height, h),
      });
      return b;
    });
  });
  rebuild("virtuals", key, () => show.screens.filter((s) => !s.at).map((s) => {
    const b = button(s);
    b.append(badge(s.key), s.name);
    return b;
  }));
}

/** The displays' small pictures: only while they're on the screen. */
const thumbs = new Thumbs(() => {
  const seen = me?.role === "control" && !document.hidden && !body.classList.contains("lost")
    && $("layout").offsetParent;
  if (!seen) return [];
  return show.screens.filter((s) => s.at && s.desktop).map((s) => s.desktop);
}, () => drawLayout(now()));

function drawRates() {
  $("rate").replaceChildren(...RATES.map((n) => {
    const text = n ? `${n} ${t("remote-fps")}` : t("remote-rate-off");
    return new Option(text, n, false, n === thumbs.fps);
  }));
}
$("rate").onchange = () => {
  thumbs.setRate(Number($("rate").value));
  drawScreens();
};

/** Draws again on each of the PC's seconds. */
let ticking = 0;
function tick() {
  clearTimeout(ticking);
  drawScreens();
  const into = (((Date.now() + offset) % 1000) + 1000) % 1000;
  ticking = setTimeout(tick, 1000 - into + 15);
}

/** Sets a button's icon and, when given, its text. */
function dress(button, icon, text) {
  button.querySelector("use").setAttribute("href", `/icons.svg#${icon}`);
  if (text !== undefined) button.querySelector("span").textContent = text;
}

/** The seek bar: where the video is, unless it's being dragged or has just been. */
const seeking = { dragged: false, from: null };
function drawSeek(media) {
  // The length of one on a virtual screen comes from the file, once it's here: Live's, not
  // that of another one waiting in Next.
  const here = media?.video && media.video === players.live.id;
  const length_ms = media?.played?.length_ms ?? (here ? players.live.length : null);
  const played = media?.played && length_ms && { ...media.played, length_ms };
  $("seek-row").hidden = !played;
  if (!played) {
    seeking.dragged = false;
    return;
  }
  $("seek").max = played.length_ms;
  const now = Date.now() + offset;
  // Just sent somewhere: on from there, until the PC has said so itself.
  if (seeking.from && now > seeking.from.since_ms + SEEK_SETTLES_MS) seeking.from = null;
  if (!seeking.dragged) {
    const from = seeking.from
      ? { ...played, at_ms: seeking.from.at_ms, since_ms: media.paused ? null : seeking.from.since_ms }
      : played;
    $("seek").value = playedAt(from, media.looping, now);
  }
  $("seek-at").textContent = length($("seek").value);
  $("seek").setAttribute("aria-valuetext", length($("seek").value));
  $("seek-length").textContent = length(played.length_ms);
}

/** A volume's list at `percent`, with a level of the PC's own among the steps. */
function drawVolume(id, percent) {
  const steps = [...new Set([...VOLUMES, percent])].sort((a, b) => a - b);
  rebuild(id, steps, () => steps.map((v) => new Option(`${v} %`, v)));
  $(id).value = percent;
}

/** The time in the typed field and what may be taken off: these change by the second. */
function drawTime(s, at) {
  const clock = s.own.clock;
  if (clock) $("typed").value = face(clock, at).digits;
  for (const b of all("#adjust button")) {
    const secs = Number(b.dataset.secs);
    b.disabled = clock ? !countsDown(clock.mode) || (secs < 0 && !canTakeOff(clock, -secs, at)) : secs < 0;
  }
}

function update() {
  if (me.role === "control") updateControl();
  drawSharing();
  keepAwake();
  tick();
}

let hadClock = false;
/** The message and the mask's shape as the PC last had them: what's typed stays until these change. */
let sentMessage = null;
let sentShape = null;
/** The size last asked for, until the PC has told it: quick taps on - and + add up. */
let sizing = null;

/** Nothing typed for one screen, or dragged there, goes to another. */
function leaveScreen() {
  seeking.from = null;
  seeking.dragged = false;
  sizing = null;
  for (const id of ["message", "typed", "shape"]) $(id).value = "";
  hadClock = false;
  sentMessage = null;
  sentShape = null;
}

/** This device works on another screen from now on. */
function choose(key) {
  leaveScreen();
  chosen = key;
  update();
}

function updateControl() {
  if (!screen()) {
    const open = show.screens.filter((s) => s.open);
    leaveScreen();
    chosen = (open.find((s) => s.audience) ?? open[0])?.key ?? null;
  }
  const row = show.screens.map((s) => [s, SECTIONS.some((x) => has(s.live, x)) || s.blackout]);
  const drawn = [chosen, row.map(([s, live]) => [s.key, s.name, s.open, live])];
  rebuild("screens", drawn, () => row.map(([s, live]) => {
    const b = document.createElement("button");
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", s.key === chosen);
    b.disabled = !s.open;
    const name = document.createElement("span");
    name.textContent = s.name;
    const square = document.createElement("span");
    square.className = "sign";
    square.append(badge(s.key));
    if (live) {
      const d = document.createElement("i");
      d.className = "live-dot";
      square.append(d);
    }
    b.append(square, name);
    b.onclick = () => choose(s.key);
    return b;
  }));
  placeLayout();
  drawSounds();
  const s = screen();
  for (const e of all("#pictures button:not(#overview *)")) e.disabled = !s;
  // Nothing of the screen it had stays to be seen.
  for (const id of ["pictures", ...SECTIONS]) $(id).classList.toggle("none", !s);
  for (const id of SECTIONS) $(id).inert = !s;
  for (const b of all("footer button")) {
    b.classList.toggle("on", Boolean(s) && SECTIONS.includes(b.dataset.tab) && has(s.live, b.dataset.tab));
  }
  if (!s) return;

  // The pictures: with Next off, all is Live.
  const next = show.preview_on;
  const set = SECTIONS.filter((x) => has(s.own, x) || has(s.live, x));
  // Off, its place stays, crossed out as on the PC.
  $("next-picture").disabled = !next;
  $("next-picture").classList.toggle("off", !next);
  $("preview").classList.toggle("on", next);
  $("send-all").disabled = !next || !SECTIONS.some((x) => s.staged[x] && has(s.own, x));
  // A virtual screen is never set with the displays.
  const own = s.key.startsWith("V");
  $("sync").classList.toggle("on", show.sync && !own);
  // It would set displays this device may not use too.
  $("sync").disabled = own || show.screens.some((x) => !x.open);
  // With no display marked it's for every one of them, and so for the PC only.
  $("panic").disabled = !show.screens.some((x) => x.audience && !x.key.startsWith("V"))
    && show.screens.some((x) => !x.open);
  $("panic").classList.toggle("on", show.panic);
  $("ftb").classList.toggle("on", s.blackout);
  dress($("ftb"), s.blackout ? "view--off" : "view");
  $("clear-all").disabled = !set.length;

  for (const x of SECTIONS) {
    $(`${x}-switch`).hidden = !next;
    light(`${x}-switch`, !s.staged[x]);
    $(`${x}-clear`).disabled = !has(s.own, x) && !has(s.live, x);
  }
  drawMedia(s);
  drawLayers(s);

  // The timer.
  const clock = s.own.clock;
  const mode = clock?.mode;
  if (mode && countsDown(mode)) lastCountdown.set(s.key, mode);
  $("typed").readOnly = Boolean(clock);
  if (!clock && hadClock) $("typed").value = "";
  hadClock = Boolean(clock);
  $("set").textContent = clock ? t("pw-clear") : t("pw-set");
  typedChanged();
  const timed = mode && mode.kind !== "clock";
  $("reset").disabled = !timed;
  const [icon, name] = {
    clock: ["time", "pw-mode-clock"], stopwatch: ["alarm--add", "pw-mode-up"],
  }[mode?.kind] ?? ["timer", "pw-mode-timer"];
  dress($("mode"), icon, t(name));
  $("mode").classList.toggle("on", Boolean(clock));
  const runs = clock && running(clock);
  const lap = runs && mode.kind === "stopwatch";
  dress($("start"), ...(lap ? ["flag", t("pw-lap")] : runs ? ["pause", t("pw-pause")] : ["play", t("pw-start")]));
  $("start").disabled = Boolean(clock) && !timed;
  const cues = !mode || countsDown(mode);
  for (const id of ["heads-up", "times-up", "fade-out"]) $(id).disabled = !cues;
  $("heads-up").classList.toggle("on", show.cues.heads_up);
  $("times-up").classList.toggle("on", show.cues.times_up);
  dress($("fade-out"), ...(show.cues.fade_out ? ["fade", t("pw-fade-out")] : ["delay", t("pw-overtime")]));
  // The message as it is on the PC, unless it's being typed here.
  if (s.own.message !== sentMessage && document.activeElement !== $("message")) {
    $("message").value = s.own.message;
  }
  sentMessage = s.own.message;
  messageChanged();
}

/** How a chosen thing is outlined: red while Live, dashed green while it waits. */
const mark = (s, section, on) => (on ? (s.staged[section] ? " is-next" : " is-live") : "");

/** Rebuilds a row of buttons only when it changed, so none goes from under a finger. */
function rebuild(id, key, make) {
  const now = JSON.stringify(key);
  const box = $(id);
  if (box.dataset.drawn === now) return;
  box.dataset.drawn = now;
  // A keyboard's place among them stays.
  const at = [...box.children].indexOf(document.activeElement);
  box.replaceChildren(...make());
  if (at >= 0) box.children[at]?.focus({ preventScroll: true });
}

function tile(url, icon, name, state, tap) {
  const b = document.createElement("button");
  b.className = `tile${state}`;
  b.setAttribute("aria-pressed", state !== "");
  b.innerHTML = url ? "<i><img alt=\"\"></i><span></span>" : `<i><svg><use href="/icons.svg#${icon}"/></svg></i><span></span>`;
  if (url) b.querySelector("img").src = url;
  b.lastElementChild.textContent = name;
  b.onclick = tap;
  return b;
}

function drawMedia(s) {
  const media = s.own.media;
  const tiles = show.places.map((p) => p && [picture(p.picture), p.kind, p.name || t(`remote-media-${p.kind}`)]);
  rebuild("places", [chosen, tiles, media?.place, s.staged.media], () => tiles.map((p, i) => {
    const on = media?.place === i + 1;
    const [url, kind, name] = p ?? [null, "picture", t("remote-empty")];
    // The one chosen, tapped again, goes, as on the PC.
    const b = tile(url, kind === "picture" ? "image" : "video", name, mark(s, "media", on), () => ask({
      command: "media", target: target(), hold: true, ...(!on && { recent: i + 1 }),
    }));
    b.disabled = !p;
    return b;
  }));
  const moves = media && media.kind !== "picture";
  $("player").hidden = !moves;
  $("video-volume").hidden = !moves || media.kind === "camera";
  if (moves) {
    dress($("play"), ...(media.paused ? ["play", t("pw-play")] : ["pause", t(media.kind === "camera" ? "pw-freeze" : "pw-pause")]));
    $("loop").classList.toggle("on", media.looping);
    dress($("video-mute"), media.muted ? "volume--mute" : "volume--up");
    $("video-mute").classList.toggle("on", media.muted);
    drawVolume("video-volume", media.muted ? 0 : media.volume_pct);
  }
  $("fits").hidden = !media;
  $("sizes").hidden = !media || media.fit === "stretch";
  if (!media) return;
  for (const b of all("[data-fit]")) {
    b.classList.toggle("on", b.dataset.fit === media.fit);
    // A video can't be tiled.
    b.disabled = b.dataset.fit === "tile" && moves;
  }
  $("media-white").classList.toggle("white", s.own.media_white);
  $("media-white").setAttribute("aria-pressed", s.own.media_white);
  $("size").textContent = `${media.size_pct} %`;
}

const shapeName = ([w, h]) => ([100, 50, 20].includes(h) ? `${Math.round(w / h * 100) / 100}:1` : `${w}:${h}`);
const mask = (change) => ask({ command: "mask", target: target(), change, hold: true });

function drawLayers(s) {
  const own = s.own.mask;
  const is = ([w, h]) => own?.kind === "aspect" && own.w === w && own.h === h;
  rebuild("shapes", [chosen, own, s.staged.mask, s.width, s.height], () => SHAPES.map((shape) => {
    const [w, h] = shape;
    const b = document.createElement("button");
    b.className = `btn${mark(s, "mask", is(shape))}`;
    b.setAttribute("aria-pressed", is(shape));
    b.textContent = shapeName(shape);
    // One of the screen's own shape would do nothing.
    b.disabled = !is(shape) && !cuts({ kind: "aspect", w, h }, s.width, s.height);
    b.onclick = () => mask(is(shape) ? "off" : { shape: { w, h } });
    return b;
  }));
  const custom = own?.kind === "aspect" && !SHAPES.some(is);
  const shape = custom ? shapeName([own.w, own.h]) : "";
  if (shape !== sentShape && document.activeElement !== $("shape")) $("shape").value = shape;
  sentShape = shape;
  $("shape").className = `field${mark(s, "mask", custom)}`;
  $("shape-set").disabled = !parseAspect($("shape").value);
  $("mask-white").classList.toggle("white", s.own.mask_white);
  $("mask-white").setAttribute("aria-pressed", s.own.mask_white);

  const tiles = show.patterns.map((p) => [picture(p.picture), p.name, p.label ?? drawWords.pattern(p.name)]);
  rebuild("patterns", [chosen, tiles, s.own.pattern, s.staged.pattern], () => tiles.map(([url, name, label]) => {
    const on = s.own.pattern === name;
    return tile(url, "grid", label, mark(s, "pattern", on), () => ask({
      command: "pattern", target: target(), pattern: on ? null : name, hold: true,
    }));
  }));
}

function light(id, live) {
  for (const b of all("button", $(id))) b.classList.toggle("on", (b.dataset.to === "live") === live);
}

// --- Control: the buttons -------------------------------------------------------------

/** A tap does one thing, a hold (or a right click) another. */
function press(button, tap, hold) {
  let held = 0;
  let done = false;
  const long = () => {
    clearTimeout(held);
    // Drawn anew, or off, under the finger: its end is never told then.
    if (!button.isConnected || button.disabled) return;
    done = true;
    hold();
  };
  button.addEventListener("pointerdown", (e) => {
    done = false;
    if (e.button === 0) held = setTimeout(long, HOLD_MS);
  });
  for (const e of ["pointerup", "pointerleave", "pointercancel"]) {
    button.addEventListener(e, () => clearTimeout(held));
  }
  button.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (!done) long();
  });
  button.addEventListener("click", (e) => {
    // A key's click (`detail` 0) is always a tap: a right click leaves none behind it.
    if (!done || e.detail === 0) tap();
    done = false;
  });
}

const live = (section, on) =>
  ask({ command: "live", target: target(), ...(section && { section }), state: on ? "on" : "off" });
$("send-all").onclick = () => live(null, true);
/** Its short form where the whole one doesn't fit. */
new ResizeObserver(() => {
  const b = $("send-all");
  b.classList.remove("tight");
  b.classList.toggle("tight", b.scrollWidth > b.clientWidth);
}).observe($("send-all"));
$("next-picture").onclick = () => live(null, false);
$("live-picture").onclick = () => show.preview_on && live(null, true);
for (const x of SECTIONS) {
  for (const b of all(`#${x}-switch button`)) b.onclick = () => live(x, b.dataset.to === "live");
  $(`${x}-clear`).onclick = () => ask({ command: "clear", target: target(), section: x });
}
$("panic").onclick = () => ask({ command: "panic", state: "toggle" });
press(
  $("ftb"),
  () => ask({ command: "blackout", target: target(), state: screen().blackout ? "off" : "on" }),
  () => ask({ command: "blackout_others", target: target(), state: "toggle" }),
);
// Off, whatever waits in Next (on any screen) is thrown away, as on the PC.
$("sync").onclick = () => ask({ command: "sync_screens", target: target(), state: "toggle" });
$("preview").onclick = () => ask({ command: "preview", state: "toggle" });
$("clear-all").onclick = () => ask({ command: "clear", target: target() });

const setMedia = (change, on = target()) => ask({ command: "media_set", target: on, change });
$("play").onclick = () => {
  seeking.from = null;
  setMedia({ pause: screen().own.media.paused ? "off" : "on" });
};
$("loop").onclick = () => setMedia({ loop: "toggle" });
$("video-mute").onclick = () => setMedia({ mute: "toggle" });
// Another level brings the sound back, as on the PC.
$("video-volume").onchange = async () => {
  const volume = Number($("video-volume").value);
  const { muted } = screen().own.media;
  const on = target();
  await setMedia({ volume }, on);
  if (muted) await setMedia({ mute: "off" }, on);
};
$("seek").addEventListener("input", () => {
  seeking.dragged = true;
  $("seek-at").textContent = length($("seek").value);
});
/** Let go: the video goes there. Not every browser says `change` when the bar ends where
    it was last let go, so the pointer's end counts too, whichever comes first. */
function seekThere() {
  if (!seeking.dragged) return;
  seeking.dragged = false;
  const at = Number($("seek").value);
  seeking.from = { at_ms: at, since_ms: Date.now() + offset };
  setMedia({ seek: at });
}
$("seek").addEventListener("change", seekThere);
$("seek").addEventListener("pointerup", () => setTimeout(seekThere));
for (const e of ["pointercancel", "blur"]) {
  $("seek").addEventListener(e, () => { seeking.dragged = false; });
}
// The arrows, as over the video on the PC.
$("seek").addEventListener("keydown", (e) => {
  const way = { ArrowLeft: -1, ArrowDown: -1, ArrowRight: 1, ArrowUp: 1 }[e.key];
  if (!way) return;
  e.preventDefault();
  $("seek").value = Number($("seek").value) + way * SEEK_STEPS_MS[e.shiftKey ? 1 : 0];
  seeking.dragged = true;
  seekThere();
  drawSeek(screen().own.media);
});
$("media-white").onclick = () => setMedia({ white: "toggle" });
for (const b of all("[data-fit]")) b.onclick = () => setMedia({ fit: b.dataset.fit });
async function setSize(to) {
  const mine = { to, until: performance.now() + SIZE_SETTLES_MS };
  sizing = mine;
  if (!await setMedia({ size: to }) && sizing === mine) sizing = null;
}
for (const b of all("[data-by]")) {
  b.onclick = () => {
    const from = sizing && performance.now() < sizing.until ? sizing.to : screen().own.media.size_pct;
    setSize(Math.min(SIZES[1], Math.max(SIZES[0], from + Number(b.dataset.by))));
  };
}
$("size").onclick = () => setSize(100);
$("mask-white").onclick = () => mask({ white: "toggle" });
$("shape").addEventListener("input", () => { $("shape-set").disabled = !parseAspect($("shape").value); });
$("shape-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const shape = parseAspect($("shape").value);
  if (!shape) return;
  $("shape").blur();
  mask({ shape: { w: shape[0], h: shape[1] } });
});

function typedChanged() {
  const typed = $("typed").value;
  const ok = Boolean(parseTyped(typed));
  const has = Boolean(screen()?.own.clock);
  $("set").disabled = !has && !ok;
  // Said once it can't become one by typing on: from the third character.
  $("typed-bad").hidden = has || ok || typed.trim().length < 3;
}
$("typed").addEventListener("input", typedChanged);
$("set").onclick = () => {
  if (screen().own.clock) return timer({ do: "off" });
  const mode = parseTyped($("typed").value);
  return mode && timer({ do: "set", mode });
};
$("typed-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const mode = parseTyped($("typed").value);
  if (screen()?.own.clock || !mode) return;
  $("typed").blur();
  // Enter sets it and starts it, as on the PC: on the screen it was typed for.
  const on = target();
  if (await timer({ do: "set", mode }, on)) timer({ do: "pause" }, on);
});

const startPause = async () => {
  const clock = screen()?.own.clock;
  const on = target();
  if (!clock && !await timer({ do: "set", mode: DEFAULT_COUNTDOWN }, on)) return;
  if (clock?.mode.kind !== "clock") timer({ do: "pause" }, on);
};
$("start").onclick = () => {
  const clock = screen().own.clock;
  if (clock && running(clock) && clock.mode.kind === "stopwatch") return timer({ do: "lap" });
  return startPause();
};
$("reset").onclick = () => timer({ do: "reset" });
$("mode").onclick = () => {
  const mode = screen().own.clock?.mode;
  const next = !mode || mode.kind === "stopwatch"
    ? lastCountdown.get(chosen) ?? DEFAULT_COUNTDOWN
    : { kind: mode.kind === "clock" ? "stopwatch" : "clock" };
  timer({ do: "set", mode: next });
};
for (const b of all("#adjust button")) {
  b.onclick = () => {
    const secs = Number(b.dataset.secs);
    timer(screen().own.clock ? { do: "adjust", secs } : { do: "set", mode: { kind: "minutes", secs } });
  };
}
const cue = (name) => ask({ command: "cue", cue: name, state: "toggle" });
$("heads-up").onclick = () => cue("heads_up");
$("times-up").onclick = () => cue("times_up");
$("fade-out").onclick = () => cue("fade_out");

/** What's typed; a tab pasted in is a space, as the PC takes no control characters. */
const typedMessage = () => $("message").value.replace(/\p{Cc}/gu, " ").trim();
/** Send, or Hide while what's in the field is what shows. */
function messageChanged() {
  const text = typedMessage();
  const shown = screen()?.own.message ?? "";
  const hide = shown !== "" && (text === shown || text === "");
  $("send").textContent = t(hide ? "pw-message-hide" : "pw-message-send");
  $("send").disabled = !hide && text === "";
}
$("message").addEventListener("input", messageChanged);
$("message-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const text = typedMessage();
  const shown = screen()?.own.message ?? "";
  const hide = shown !== "" && (text === shown || text === "");
  if (!hide && !text) return;
  $("message").blur();
  timer({ do: "message", text: hide ? "" : text });
});

const SOUND_ICONS = {
  ding: "notification", bells: "notification--new", announcement: "bullhorn",
  playlist: "music", sound: "document--audio",
};
const sound = (s, action) => ask({ command: "sound", slot: s.number - 1, action });

function drawSounds() {
  const button = (number, icon, label, on, loop, tap, hold) => {
    const b = document.createElement("button");
    b.className = `btn${on ? " on" : ""}${loop ? " loop" : ""}`;
    b.setAttribute("aria-label", `${label} ${number}`);
    b.setAttribute("aria-pressed", on);
    b.innerHTML = `<small></small><svg><use href="/icons.svg#${icon}"/></svg>`;
    b.firstElementChild.textContent = number;
    press(b, tap, hold);
    return b;
  };
  rebuild("buttons", [show.music, show.sounds], () => [
    button(0, show.music ? "pause" : "music", t("remote-music"), show.music, false,
      () => ask({ command: "music", state: "toggle" }),
      () => soundMenu([["renew", "remote-new-piece", () => ask({ command: "music_shuffle" })]])),
    ...show.sounds.filter((s) => s.filled).map((s) => button(
      s.number, s.playing ? "stop--filled" : SOUND_ICONS[s.icon], t("remote-sound"), s.playing, s.looping,
      () => sound(s, s.playing ? "stop" : "play"),
      () => {
        const rows = [["play", "pw-play", () => sound(s, "play")], ["stop--filled", "remote-stop", () => sound(s, "stop")]];
        if (s.icon === "playlist") rows.push(["skip--back", "remote-back", () => sound(s, "back")]);
        // The built-in sounds don't loop.
        if (["playlist", "sound"].includes(s.icon)) {
          rows.push([s.looping ? "checkbox--checked" : "checkbox", "remote-loop", () => sound(s, { loop: s.looping ? "off" : "on" })]);
        }
        soundMenu(rows);
      },
    )),
  ]);
  const v = show.volume;
  $("mute").hidden = $("volume").hidden = !v;
  if (v) {
    drawVolume("volume", v.muted ? 0 : v.percent);
    dress($("mute"), v.muted ? "volume--mute" : "volume--up");
    $("mute").classList.toggle("on", v.muted);
  }
}

function soundMenu(rows) {
  $("sound-menu").replaceChildren(...rows.map(([icon, id, run]) => {
    const b = document.createElement("button");
    b.className = "btn";
    b.innerHTML = `<svg><use href="/icons.svg#${icon}"/></svg><span></span>`;
    b.lastElementChild.textContent = t(id);
    b.onclick = () => {
      $("sound-menu").close();
      run();
    };
    return b;
  }));
  $("sound-menu").showModal();
}
$("stop-sounds").onclick = () => ask({ command: "sound", action: "stop" });
$("mute").onclick = () => ask({ command: "mute", state: show.volume.muted ? "off" : "on", fade: true });
$("volume").onchange = () => ask({ command: "volume", percent: Number($("volume").value), fade: true });

function tab(name) {
  body.dataset.tab = name;
  for (const b of all("footer button")) b.setAttribute("aria-selected", b.dataset.tab === name);
}
for (const b of all("footer button")) b.onclick = () => tab(b.dataset.tab);

/** The section this device's keys act on: the open tab, or where all show the one the
    pointer (or Tab) went to last. As on the PC, a mouse that leaves takes it along. */
let over = null;
const tabbed = () => getComputedStyle(document.querySelector("#control footer")).display !== "none";
const focused = () => (tabbed() ? SECTIONS.find((x) => x === body.dataset.tab) : over);
function setOver(section) {
  over = section;
  for (const x of SECTIONS) $(x).classList.toggle("focused", x === section);
}
for (const x of SECTIONS) {
  for (const e of ["pointerenter", "focusin"]) $(x).addEventListener(e, () => setOver(x));
}
$("sections").addEventListener("pointerleave", (e) => e.pointerType === "mouse" && setOver(null));

/** Next and Live by key, as on the PC: Ctrl+Enter puts the section Live, Ctrl+Shift+Enter
    in Next, Shift+Space the other way round; over the pictures, that's every section. */
function switchKey(e) {
  if (e.altKey || e.metaKey || e.repeat || !show.preview_on) return false;
  const [s, x] = [screen(), focused()];
  if (e.key === "Enter" && e.ctrlKey && x) {
    if (e.shiftKey) live(x, false);
    else if (has(s.own, x)) live(x, true);
    return true;
  }
  if (e.key !== " " || !e.shiftKey || e.ctrlKey) return false;
  if ($("pictures").matches(":hover")) live(null, !SECTIONS.some((y) => has(s.own, y) && !s.staged[y]));
  else if (x) live(x, s.staged[x]);
  else return false;
  return true;
}

/** The Show panel's keys, on a device with a keyboard. */
addEventListener("keydown", (e) => {
  if (me?.role !== "control" || body.classList.contains("lost") || !screen()) return;
  // The lists and the seek bar have no use of their own for these keys.
  if (e.target.matches("input:not([type=range])") || document.querySelector("dialog[open]")) return;
  if (switchKey(e)) {
    e.preventDefault();
    return;
  }
  if (e.ctrlKey || e.altKey || e.metaKey || e.shiftKey || e.repeat) return;
  const press = {
    PageUp: startPause, Home: () => $("mode").click(), End: () => $("times-up").click(),
    PageDown: () => $("heads-up").click(), Delete: () => $("ftb").click(),
    Insert: () => $("typed").focus(),
    " ": !e.target.matches("button, select") && screen().own.clock && startPause,
  }[e.key];
  if (!press) return;
  e.preventDefault();
  press();
});

// --- Watch, the menu, the rest --------------------------------------------------------

let touched = 0;
/** Shows Watch's buttons for a while: only a hand on the device brings them. */
function touch() {
  body.classList.add("touched");
  clearTimeout(touched);
  touched = setTimeout(() => body.classList.remove("touched"), 4000);
}
let pointed = "";
addEventListener("pointermove", (e) => {
  // Browsers also say so when the picture under a resting mouse changes.
  const at = `${e.screenX} ${e.screenY}`;
  if (pointed && at !== pointed) touch();
  pointed = at;
});
for (const e of ["pointerdown", "keydown"]) addEventListener(e, touch);
// A browser lets a page play sound only from a press: this one.
$("sound-here").onclick = () => {
  players.watch.setSound(!players.watch.sound);
  drawScreens();
};
// iPhone's Safari has no full screen for a page: Add to Home Screen gives one.
$("full").hidden = !document.documentElement.requestFullscreen;
$("full").onclick = () => (document.fullscreenElement
  ? document.exitFullscreen()
  : document.documentElement.requestFullscreen());
document.addEventListener("fullscreenchange", () => {
  const on = !!document.fullscreenElement;
  dress($("full"), on ? "minimize" : "maximize");
  $("full").setAttribute("aria-label", t(on ? "remote-full-screen-exit" : "remote-full-screen"));
});

let lock = null;
let locking = false;
/** A screen that shows the show mustn't go to sleep, where the browser lets a page ask. */
async function keepAwake() {
  if (!me || document.visibilityState !== "visible" || lock || locking || !navigator.wakeLock) return;
  locking = true;
  try {
    const got = await navigator.wakeLock.request("screen");
    lock = got.released ? null : got;
    got.addEventListener("release", () => { if (lock === got) lock = null; });
  } catch {
    // Low battery, or the browser says no.
  }
  locking = false;
  // Put out meanwhile.
  if (!me) letSleep();
}
/** A device that's out may go to sleep. */
function letSleep() {
  lock?.release().catch(() => {});
  lock = null;
}

for (const d of all("dialog")) {
  d.addEventListener("click", (e) => e.target === d && d.close());
}

let toasting = 0;
function toast(text) {
  $("toast").textContent = text;
  $("toast").classList.add("on");
  clearTimeout(toasting);
  toasting = setTimeout(() => $("toast").classList.remove("on"), 3000);
}

let revealing = 0;
/** Says which device this is, across a room: its letter and address, flashing, and a tone. */
function reveal() {
  const [letter, name, address] = $("flash").children;
  // A Control device has no screen: its name is all there is.
  const s = me.role === "watch" && show.screens[0];
  letter.textContent = s ? sign(s.key) : "";
  name.textContent = me.name;
  address.textContent = me.address ?? "";
  $("flash").classList.add("on");
  clearTimeout(revealing);
  revealing = setTimeout(() => $("flash").classList.remove("on"), REVEAL_MS);
  tone();
}

let audio = null;
/** Browsers give a page sound only once it was touched: got ready then, for Reveal. */
function readyTone() {
  audio ??= window.AudioContext && new AudioContext();
  audio?.resume().catch(() => {});
}
for (const e of ["pointerup", "keydown"]) addEventListener(e, readyTone);

async function tone() {
  const from = performance.now();
  audio ??= window.AudioContext && new AudioContext();
  if (!audio) return;
  // Refused until a touch, which may come much later: then it's no longer wanted.
  await audio.resume().catch(() => {});
  if (audio.state !== "running" || performance.now() - from > REVEAL_MS) return;
  const [wave, gain, at] = [audio.createOscillator(), audio.createGain(), audio.currentTime];
  wave.frequency.value = TONE_HZ;
  // In and out softly: cut off, it would click.
  gain.gain.setValueAtTime(0, at);
  gain.gain.linearRampToValueAtTime(TONE_GAIN, at + 0.01);
  gain.gain.setValueAtTime(TONE_GAIN, at + TONE_SECS - 0.05);
  gain.gain.linearRampToValueAtTime(0, at + TONE_SECS);
  wave.connect(gain).connect(audio.destination);
  wave.start(at);
  wave.stop(at + TONE_SECS);
}

// --- Start ----------------------------------------------------------------------------

async function load() {
  try {
    words = await (await fetch("/words.json", { signal: within(QUIET_MS) })).json();
  } catch {
    setTimeout(load, RETRY_MS);
    return;
  }
  document.title = t("remote-title");
  for (const e of all("[data-t]")) e.textContent = t(e.dataset.t);
  drawRates();
  for (const e of all("[data-label]")) e.setAttribute("aria-label", t(e.dataset.label));
  for (const e of all("[data-hint]")) e.placeholder = t(e.dataset.hint);
  tab("timer");
  linked = pinFromLink() ?? linked;
  start();
}
load();
