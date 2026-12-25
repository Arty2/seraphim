// What Debug says of this device, its link and its pictures. For reading out or a
// screenshot; nothing of it leaves the device.

/** Browsers by how they name themselves; most say Chrome or Safari too, so those are last.
    The same as `browser_from_agent` in devices.rs. */
const BROWSERS = [
  [/Edg(?:A|iOS)?\/([\d.]+)/, "Edge"], [/OPR\/([\d.]+)/, "Opera"],
  [/SamsungBrowser\/([\d.]+)/, "Samsung Internet"], [/Vivaldi\/([\d.]+)/, "Vivaldi"],
  [/DuckDuckGo\/([\d.]+)/, "DuckDuckGo"], [/(?:Firefox|FxiOS)\/([\d.]+)/, "Firefox"],
  [/(?:Chrome|CriOS|Chromium)\/([\d.]+)/, "Chrome"], [/Version\/([\d.]+).*Safari\//, "Safari"],
];
const SYSTEMS = [
  [/(?:iPhone|CPU) OS ([\d_]+)/, "iOS"], [/Android ([\d.]+)/, "Android"], [/Tizen ([\d.]+)/, "Tizen"],
  [/(Web0S)/, "webOS"], [/(CrOS)/, "ChromeOS"], [/Windows NT ([\d.]+)/, "Windows"],
  // Every newer one still says 10.15.7, and an iPad says it's a Mac.
  [/(Macintosh)/, "macOS or iPadOS"], [/(Linux)/, "Linux"],
];
/** Named without a version: what the browser says there isn't one, or is always the same. */
const NO_VERSION = ["webOS", "ChromeOS", "macOS or iPadOS", "Linux"];
/** From this platform version on, Windows is 11. */
const WINDOWS_11 = 13;

const find = (list, agent) => {
  for (const [mark, name] of list) {
    const m = mark.exec(agent);
    if (m) return [name, m[1].replaceAll("_", ".")];
  }
  return null;
};

/** The browser and system a `User-Agent` names; `hints`: what `userAgentData` adds, in the
    browsers that have it, as the agent there leaves out the real versions. */
export function who(agent, hints = {}) {
  const b = find(BROWSERS, agent);
  const s = find(SYSTEMS, agent);
  const full = hints.fullVersionList?.find((x) => b && x.brand.includes(b[0]))?.version;
  let system = s ? (NO_VERSION.includes(s[0]) ? s[0] : s.join(" ")) : "unknown";
  const v = hints.platformVersion;
  if (v && hints.platform === "Windows") system = `Windows ${parseInt(v, 10) >= WINDOWS_11 ? "11" : "10"}`;
  else if (v && hints.platform) system = `${hints.platform} ${v}`;
  return { browser: b ? `${b[0]} ${full ?? b[1]}` : "unknown", system: [system, hints.model].filter(Boolean).join(", ") };
}

let hints = {};
/** Asks the browser for its real versions; they come a moment later, where it has them. */
export function askHints() {
  navigator.userAgentData?.getHighEntropyValues(["platformVersion", "fullVersionList", "model"])
    .then((h) => { hints = h; }).catch(() => {});
}

const TYPES = [
  ["H.264", 'video/mp4; codecs="avc1.42e01f"'], ["HEVC", 'video/mp4; codecs="hvc1.1.6.L93.B0"'],
  ["AV1", 'video/mp4; codecs="av01.0.04M.08"'], ["VP9", 'video/webm; codecs="vp9"'],
];
const SOUNDS = [
  ["AAC", 'audio/mp4; codecs="mp4a.40.2"'], ["MP3", "audio/mpeg"], ["Opus", 'audio/webm; codecs="opus"'],
  ["FLAC", "audio/flac"], ["AC-3", 'audio/mp4; codecs="ac-3"'],
];
/** Those of `types` a `<video>` says it can play, and those it can't. */
function able(types) {
  const v = document.createElement("video");
  const [can, no] = [[], []];
  for (const [name, type] of types) (v.canPlayType(type) ? can : no).push(name);
  return `${can.join(", ") || "nothing"}${no.length ? `; not ${no.join(", ")}` : ""}`;
}
let [plays, hears] = [null, null];
/** What it can play from a file, and whether it can show a live desktop. */
function canPlay() {
  if (plays) return plays;
  const Source = globalThis.ManagedMediaSource ?? globalThis.MediaSource;
  const live = Source?.isTypeSupported(TYPES[0][1]);
  plays = [
    able(TYPES),
    live ? "yes" : Source ? "no, not H.264" : "no, no Media Source",
  ];
  return plays;
}

/** This device: what it is, the browser's window on it, and what it can play. */
export function device(address) {
  const { browser, system } = who(navigator.userAgent, hints);
  const k = devicePixelRatio;
  const [can, live] = canPlay();
  return {
    address, browser, system,
    screen: `${Math.round(screen.width * k)} x ${Math.round(screen.height * k)}, scale ${Math.round(k * 100)} %`,
    window: `${innerWidth} x ${innerHeight}`,
    "full screen": yes(document.fullscreenElement),
    processors: navigator.hardwareConcurrency,
    memory: navigator.deviceMemory && `${navigator.deviceMemory} GB`,
    "can play": can,
    "can show live desktop": live,
  };
}

/** The network the PC is on, as the PC says. */
export function pcNetwork({ name, wifi, speed }) {
  return {
    network: wifi === undefined ? null : wifi ? "Wi-Fi" : "cable",
    "network name": name,
    "network speed": speed && `${Math.round(speed / 1e6)} Mbit/s`,
  };
}

/** What the browser says of this device's own network, where it does. */
export function network() {
  const c = navigator.connection;
  return {
    "device network": navigator.onLine ? c?.type : "offline",
    "device speed": c?.downlink && `about ${c.downlink} Mbit/s`,
  };
}

/** What goes wrong in the page itself, the latest last. */
export const errors = [];
const [ERRORS_KEPT, ERROR_LONGEST] = [3, 160];
export function keepError(what) {
  errors.push(`${stamp()} ${String(what?.message ?? what).slice(0, ERROR_LONGEST)}`);
  if (errors.length > ERRORS_KEPT) errors.shift();
}

/** How far the PC's local time is ahead of this device's UTC, ms: every time in Debug is the
    PC's, to be found in its log. */
export const clock = { ahead: 0 };
export const pcTime = () => new Date(Date.now() + clock.ahead).toISOString();
export const stamp = () => pcTime().slice(11, 19);
/** `+02:00`, of seconds. */
export function zone(secs) {
  const m = Math.abs(Math.round(secs / 60));
  const two = (n) => String(n).padStart(2, "0");
  return `${secs < 0 ? "-" : "+"}${two(Math.floor(m / 60))}:${two(m % 60)}`;
}

export const yes = (on) => (on ? "yes" : "no");
/** A section's keys and values, without those that aren't known. */
export const known = (section) => Object.entries(section).filter(([, v]) => v !== null && v !== undefined && v !== "" && v !== false);
/** Quoted only where YAML would take it for something else. */
const plain = (v) => {
  const s = String(v).replace(/\s+/g, " ").trim();
  return /^[\p{L}\p{N}+/-]/u.test(s) && !/^-( |$)|: |:$| #/.test(s) ? s : JSON.stringify(s);
};
/** All of it as YAML, which people read too: `[name, section]`s, or `[name, value]`s. */
export function yaml(sections) {
  return sections.flatMap(([name, section]) => {
    if (typeof section !== "object") return [`${name}: ${plain(section)}`];
    const lines = known(section).map(([k, v]) => `  ${k}: ${plain(v)}`);
    return lines.length ? [`${name}:`, ...lines] : [];
  }).join("\n");
}

/** Whether a `<video>`'s file has sound: each browser says it its own way, or not at all. */
function hasSound(v) {
  if (v.audioTracks) return yes(v.audioTracks.length);
  if (v.mozHasAudio !== undefined) return yes(v.mozHasAudio);
  // How much of it was read so far: none yet isn't none.
  if (v.webkitAudioDecodedByteCount !== undefined) return v.webkitAudioDecodedByteCount ? "yes" : "none so far";
  return null;
}
/** The sound: a video's, and what this device plays it on. `v`: the `<video>`, when there's
    one; `off`: why it's silent; `out`: the page's `AudioContext`, once it was touched. */
export function sound(v, off, out) {
  hears ??= able(SOUNDS);
  const ms = out && ((out.baseLatency ?? 0) + (out.outputLatency ?? 0)) * 1000;
  return {
    state: off ? `off, ${off}` : "on",
    volume: v && `${Math.round(v.volume * 100)} %`,
    "video has sound": v && hasSound(v),
    "allowed by the browser": yes(out?.state === "running") + (out?.state === "running" ? "" : ", not before a touch"),
    output: out && `${out.sampleRate} Hz, ${out.destination.maxChannelCount} channels`,
    delay: ms > 0 && `${Math.round(ms)} ms`,
    "can play": hears,
  };
}

const READY = ["nothing", "size only", "this frame only", "a little", "enough"];
const LOADING = ["empty", "idle", "loading", "no source"];
/** A `<video>`: its sizes, how far it is, and what holds it up. */
export function video(v) {
  const q = v.getVideoPlaybackQuality?.();
  const box = v.getBoundingClientRect();
  const s = (n) => (Number.isFinite(n) ? n.toFixed(1) : "?");
  let ahead = 0;
  for (let i = 0; i < v.buffered.length; i += 1) {
    if (v.buffered.start(i) <= v.currentTime) ahead = Math.max(0, v.buffered.end(i) - v.currentTime);
  }
  return {
    size: `${v.videoWidth} x ${v.videoHeight}`,
    "drawn at": `${Math.round(box.width)} x ${Math.round(box.height)}`,
    position: `${s(v.currentTime)} s of ${s(v.duration)} s`,
    speed: v.playbackRate.toFixed(2),
    paused: v.paused && "yes",
    seeking: v.seeking && "yes",
    ended: v.ended && "yes",
    loaded: `${READY[v.readyState]}, ${s(ahead)} s ahead`,
    loading: LOADING[v.networkState],
    frames: q && `${q.totalVideoFrames - q.droppedVideoFrames} shown, ${q.droppedVideoFrames} dropped`,
  };
}
