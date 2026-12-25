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
let plays = null;
/** What it can play from a file, and whether it can show a live desktop. */
function canPlay() {
  if (plays) return plays;
  const v = document.createElement("video");
  const [yes, no] = [[], []];
  for (const [name, type] of TYPES) (v.canPlayType(type) ? yes : no).push(name);
  const Source = globalThis.ManagedMediaSource ?? globalThis.MediaSource;
  const live = Source?.isTypeSupported(TYPES[0][1]);
  plays = [
    `${yes.join(", ") || "nothing"}${no.length ? `; not ${no.join(", ")}` : ""}`,
    `live desktop: ${live ? "yes" : Source ? "no, not H.264" : "no, no Media Source"}`,
  ];
  return plays;
}

/** This device: what it is and what it can play. */
export function device(address) {
  const { browser, system } = who(navigator.userAgent, hints);
  return [address ?? "address not known", browser, system, ...canPlay()];
}

/** The browser's window the page is in, and the screen that's on. */
export function page() {
  const k = Math.round(devicePixelRatio * 100) / 100;
  return [
    `${innerWidth} × ${innerHeight} at ${Math.round(k * 100)} %`,
    `the device's screen: ${Math.round(screen.width * k)} × ${Math.round(screen.height * k)}`,
    [document.fullscreenElement && "full screen", document.hidden && "hidden"].filter(Boolean).join(", "),
  ];
}

/** The network the PC is on, as the PC says. */
export function pcNetwork({ name, wifi, speed }) {
  if (wifi === undefined) return null;
  const rate = speed && `${Math.round(speed / 1e6)} Mbit/s`;
  return `PC on ${[wifi ? "Wi-Fi" : "a cable", name && `"${name}"`].filter(Boolean).join(" ")}${rate ? `, ${rate}` : ""}`;
}

/** What the browser says of the network, where it does. */
export function network() {
  const c = navigator.connection;
  const said = [c?.type, c?.downlink && `about ${c.downlink} Mbit/s`].filter(Boolean).join(", ");
  return [!navigator.onLine && "the device says it's offline", said && `device: ${said}`];
}

const READY = ["nothing yet", "its size only", "this picture only", "a little ahead", "enough ahead"];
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
  return [
    `${v.videoWidth} × ${v.videoHeight}, drawn ${Math.round(box.width)} × ${Math.round(box.height)}`,
    `at ${s(v.currentTime)} of ${s(v.duration)} s, × ${v.playbackRate.toFixed(2)}`,
    [v.paused && "paused", v.seeking && "seeking", v.ended && "ended", v.muted ? "silent" : `sound ${Math.round(v.volume * 100)} %`]
      .filter(Boolean).join(", "),
    `has ${READY[v.readyState]}, ${s(ahead)} s; ${LOADING[v.networkState]}`,
    q && `${q.totalVideoFrames} pictures, ${q.droppedVideoFrames} dropped`,
  ];
}
