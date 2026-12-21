// What a screen shows at a moment, worked out as seraphim-core's show.rs does.
// tests/vectors.rs writes what the Rust says into vectors.json; face.test.mjs checks
// that this says the same.

const WARN_STEPS = [[60, 30], [120, 60], [600, 120]];
const LONG_WARN = 300;
const DAY = 86400;
export const MAX_COUNTDOWN = 100 * 3600 - 1;

export const BLACK = "#000000";
export const WHITE = "#ffffff";
export const COLORS = { normal: WHITE, warning: "#ff832b", over: "#da1e28", paused: "#f1c21b" };

const two = (n) => String(n).padStart(2, "0");
const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));

/** Past an hour H:MM:SS, else MM:SS (or M:SS for a lap). */
const spell = (s, long) => (long
  ? `${Math.floor(s / 3600)}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}`
  : `${two(Math.floor(s / 60))}:${two(s % 60)}`);

const lapText = (s) => (s >= 3600
  ? spell(s, true)
  : `${Math.floor(s / 60)}:${two(s % 60)}`);

const warnSecs = (total) => (WARN_STEPS.find(([upTo]) => total <= upTo) ?? [0, LONG_WARN])[1];

export const countsDown = (mode) => mode.kind === "minutes" || mode.kind === "until";

/** A countdown's length if it started now. */
function lengthNow(mode, now) {
  if (mode.kind === "minutes") return clamp(mode.secs, 0, MAX_COUNTDOWN);
  const d = Math.min(mode.minute_of_day, 1440) * 60 - now.local;
  return d <= 0 ? d + DAY : d;
}

/** Seconds left on a countdown: its full length before Start. */
export function left(clock, now) {
  return clock.ends_at == null
    ? lengthNow(clock.mode, now)
    : clock.ends_at - (clock.paused_at ?? now.unix);
}

export const running = (clock) => clock.ends_at != null && clock.paused_at == null;

/** Whether `secs` can be taken off: more than that is left. */
export function canTakeOff(clock, secs, now) {
  if (!countsDown(clock.mode)) return false;
  if (clock.ends_at == null && clock.mode.kind === "until") return true;
  return left(clock, now) > secs;
}

/** The clock's face at `now` ({unix, local}: Unix seconds, seconds since midnight). */
export function face(clock, now) {
  const f = { digits: "", plus: false, band: "normal", colon: true, paused: false, warned: false, laps: [] };
  if (clock.mode.kind === "clock") {
    const s = now.local % DAY;
    f.digits = `${two(Math.floor(s / 3600))}:${two(Math.floor(s / 60) % 60)}`;
    f.colon = s % 2 === 0;
    return f;
  }
  const started = clock.ends_at != null;
  if (clock.mode.kind === "stopwatch") {
    const up = started ? Math.max(0, (clock.paused_at ?? now.unix) - clock.ends_at) : 0;
    f.digits = spell(up, up >= 3600);
    f.paused = started && clock.paused_at != null;
    if (f.paused) f.band = "paused";
    f.laps = [...(clock.laps ?? [])].reverse().map(lapText);
    return f;
  }
  const total = started ? clock.total_secs : lengthNow(clock.mode, now);
  const l = left(clock, now);
  f.paused = started && clock.paused_at != null && l > 0;
  f.warned = started && l <= warnSecs(total);
  f.plus = l < 0;
  f.band = l < 0 ? "over" : f.paused ? "paused" : f.warned ? "warning" : "normal";
  f.digits = spell(Math.abs(l), total >= 3600 && l >= 0);
  return f;
}

/** The marks above a countdown: the bell while Heads Up is to come, the bells while
    Time's Up is. As the app's marks.rs. */
export function marks(clock, f, cues) {
  if (!countsDown(clock.mode) || f.band === "over") return [];
  const plain = f.paused ? COLORS.paused : WHITE;
  const out = [];
  if (cues.heads_up && !f.warned) out.push(["notification", plain]);
  if (cues.times_up) out.push(["notification--new", f.warned && !f.paused ? COLORS.warning : plain]);
  return out;
}

/** The part of a w × h screen its mask leaves showing. */
export function visible(mask, w, h) {
  if (!mask) return { x: 0, y: 0, w, h };
  if (mask.kind === "aspect") {
    const [aw, ah] = [Math.max(1, mask.w), Math.max(1, mask.h)];
    let vw = w;
    let vh = Math.floor(vw * ah / aw);
    if (vh > h) {
      vh = h;
      vw = Math.floor(vh * aw / ah);
    }
    return { x: Math.floor((w - vw) / 2), y: Math.floor((h - vh) / 2), w: vw, h: vh };
  }
  const cut = (share, of) => Math.round(Math.fround(clamp(Math.fround(share), 0, Math.fround(0.45)) * of));
  const [l, t, r, b] = [cut(mask.left, w), cut(mask.top, h), cut(mask.right, w), cut(mask.bottom, h)];
  return { x: l, y: t, w: Math.max(1, w - l - r), h: Math.max(1, h - t - b) };
}

/** The ground under the timer and round the media. */
export const ground = (layers) =>
  ((layers.media ? layers.media_white : layers.timer_white) ? WHITE : BLACK);

/** The color to draw `color` in: white turns black on a white ground. */
export function ink(layers, color) {
  const dark = layers.media ? layers.timer_white : ground(layers) === WHITE;
  return color === WHITE && dark ? BLACK : color;
}

const HAS = {
  timer: (l) => Boolean(l.clock || l.message),
  media: (l) => Boolean(l.media),
  mask: (l) => Boolean(l.mask),
  pattern: (l) => Boolean(l.pattern),
};
const FIELDS = {
  timer: ["clock", "message", "timer_white"],
  media: ["media", "media_white"],
  mask: ["mask", "mask_white"],
  pattern: ["pattern"],
};
export const SECTIONS = Object.keys(HAS);

export const has = (layers, section) => HAS[section](layers);

/** What the screen would show with everything waiting put Live. */
export function preview(screen) {
  const out = { ...screen.live };
  for (const s of SECTIONS) {
    if (screen.staged[s] && has(screen.own, s)) {
      for (const f of FIELDS[s]) out[f] = screen.own[f];
    }
  }
  return out;
}

export const isClear = (layers) => !SECTIONS.some((s) => has(layers, s));

/** A timer as typed, read as show::parse_typed does: 15, 7m30, 90s, 1830, 18:30 or 0;
    null when it isn't one. */
export function parseTyped(text) {
  const s = text.trim().toLowerCase();
  const countdown = (secs) =>
    (secs > 0 && secs <= MAX_COUNTDOWN ? { kind: "minutes", secs } : null);
  let m = /^(\d{1,3})m(?:(\d{1,2})s?)?$/.exec(s);
  if (m) {
    const secs = Number(m[2] ?? 0);
    return secs < 60 ? countdown(Number(m[1]) * 60 + secs) : null;
  }
  m = /^(\d{1,5})s$/.exec(s);
  if (m) return countdown(Number(m[1]));
  m = /^(\d{1,2}):(\d{2})$/.exec(s) ?? /^(\d{2})(\d{2})$/.exec(s);
  if (m) {
    const minute = Number(m[1]) * 60 + Number(m[2]);
    return Number(m[2]) < 60 && minute <= 1440 ? { kind: "until", minute_of_day: minute } : null;
  }
  if (s === "0") return { kind: "stopwatch" };
  return /^\d{1,3}$/.test(s) ? countdown(Number(s) * 60) : null;
}
