// The media's video, played here from the file itself and kept in step with the PC's. It
// lies behind the drawn screen (draw.js), which is left clear where it plays: the timer,
// the masks and the black stay on top.

import { sound, stamp, video as told } from "./debug.js";
import { chase, ground, lay, playedAt } from "./face.js";
import { within } from "./thumbs.js";

/** A video that stopped coming is asked for again after this. */
const RETRY_MS = 3000;
/** One that should play but got nothing for this long: the link went without a word, and
    the browser may wait for ever. */
const STUCK_MS = 10000;
/** Safari may refuse to stream from Seraphim's own certificate, though the page may read
    the file: up to this size it's read whole and played from here. */
const WHOLE_MOST = 256 * 1024 * 1024;
const SAFARI = "GestureEvent" in window;
/** The longest a seek is taken to last, when the next is aimed ahead by it. */
const SEEK_MOST_MS = 4000;

const FLIPS = { horizontal: "scale(-1, 1)", vertical: "scale(1, -1)" };

/** A video that starts by itself: silent, in its place on the page. */
export function silentVideo() {
  const v = document.createElement("video");
  v.playsInline = true;
  v.muted = true;
  v.preload = "auto";
  v.disablePictureInPicture = true;
  // An iPhone reads the attributes.
  for (const a of ["playsinline", "muted"]) v.setAttribute(a, "");
  return v;
}

/** How `screen` fills the whole of `stage`, which fills `room`: as the PC says for a
    virtual screen. One that stands upright is turned on a device lying on its side, as a
    display's is; on one held upright it's upright already. */
export function dressStage(stage, room, screen) {
  const svg = stage.querySelector("svg");
  const fit = screen?.fit ?? "fit";
  const stands = screen?.turned_deg ?? 0;
  const held = stands % 180 && room.clientHeight > room.clientWidth;
  const turn = held ? stands - 90 : stands;
  const [w, h] = turn % 180 ? [room.clientHeight, room.clientWidth] : [room.clientWidth, room.clientHeight];
  svg.dataset.fit = fit;
  svg.setAttribute("preserveAspectRatio", { cover: "xMidYMid slice", stretch: "none" }[fit] ?? "xMidYMid meet");
  Object.assign(stage.style, turn
    ? { width: `${w}px`, height: `${h}px`, transform: `rotate(${turn}deg)` }
    : { width: "", height: "", transform: "" });
}

/** Puts `box` where `screen` is within its drawing `svg`; how many page pixels one of the
    screen's is, across and down. */
export function placeBox(box, svg, { width: w, height: h }, background) {
  const [cw, ch] = [svg.clientWidth, svg.clientHeight];
  let [kx, ky] = [cw / w, ch / h];
  if (svg.dataset.fit !== "stretch") {
    kx = svg.dataset.fit === "cover" ? Math.max(kx, ky) : Math.min(kx, ky);
    ky = kx;
  }
  Object.assign(box.style, {
    left: `${(cw - w * kx) / 2}px`, top: `${(ch - h * ky) / 2}px`,
    width: `${w * kx}px`, height: `${h * ky}px`, background,
  });
  return [kx, ky];
}

export class Player {
  /** @param stage holds the drawn screen; @param changed called when it starts to show. */
  constructor(stage, changed) {
    this.svg = stage.querySelector("svg");
    this.box = document.createElement("span");
    this.box.className = "play";
    this.box.hidden = true;
    this.video = silentVideo();
    this.box.append(this.video);
    stage.prepend(this.box);
    this.changed = changed;
    /** The video wanted (its id in the state), or null. */
    this.id = null;
    /** This device can't play it. */
    this.failed = false;
    /** It's in the picture now, moving or not. */
    this.shows = false;
    /** The person asked for its sound here. */
    this.sound = false;
    this.seekStarted = 0;
    this.seekTook = 0;
    this.last = null;
    this.whole = null;
    /** For Debug: what last went wrong, and whether the browser won't start it. */
    this.wrong = null;
    this.refused = false;
    const v = this.video;
    v.addEventListener("loadedmetadata", () => {
      // Its sound alone can be played (HEVC, in many browsers): not here, then.
      if (v.videoWidth) return;
      this.wrong = "no picture in it this browser can play";
      this.fail();
    });
    v.addEventListener("loadeddata", changed);
    v.addEventListener("seeked", () => {
      this.seekTook = Math.min(SEEK_MOST_MS, performance.now() - this.seekStarted);
    });
    v.addEventListener("error", () => this.broke());
    this.heard = 0;
    for (const e of ["progress", "timeupdate", "seeked"]) {
      v.addEventListener(e, () => { this.heard = performance.now(); });
    }
    // Where even a silent video waits for a press (an iPhone saving its battery).
    addEventListener("pointerdown", () => this.last && this.play());
    new ResizeObserver(() => this.last && this.place()).observe(this.svg);
  }

  /** The video's length, ms, once known. */
  get length() {
    const ms = this.video.duration * 1000;
    return this.shows && Number.isFinite(ms) ? ms : null;
  }

  stop() {
    this.load(null);
    this.last = null;
    this.shows = false;
    this.box.hidden = true;
  }

  load(id) {
    if (this.id === id) return;
    // Asked for again after an error, it's the same one: why stays.
    if (id && id !== this.asked) this.wrong = null;
    this.asked = id ?? this.asked;
    this.id = id;
    this.failed = false;
    clearTimeout(this.retry);
    this.reading?.abort();
    this.reading = null;
    if (this.whole) URL.revokeObjectURL(this.whole);
    this.whole = null;
    this.heard = performance.now();
    this.seekTook = 0;
    if (id) {
      this.video.src = `/video/${id}`;
    } else {
      this.video.removeAttribute("src");
    }
    this.video.load();
  }

  fail() {
    this.failed = true;
    this.video.removeAttribute("src");
    this.video.load();
    this.changed();
  }

  /** The browser gave up on it: the link went, or it can't play it. */
  async broke() {
    const { id } = this;
    const code = this.video.error?.code;
    if (!id || !this.video.hasAttribute("src")) return;
    const say = (what) => { this.wrong = `${stamp()} ${what}`; };
    say(`error ${code} ${this.video.error?.message ?? ""}`);
    const again = () => {
      this.retry = setTimeout(() => {
        if (this.id !== id) return;
        this.id = null;
        this.changed();
      }, RETRY_MS);
    };
    if (code === MediaError.MEDIA_ERR_NETWORK) return again();
    // "Not supported" is also what a refused or lost connection says: ask for one byte.
    let size = 0;
    try {
      const r = await fetch(`/video/${id}`, { headers: { Range: "bytes=0-0" }, signal: within(STUCK_MS) });
      size = Number(r.headers.get("Content-Range")?.split("/")[1]);
      if (this.id !== id) return;
      if (!r.ok) {
        say(`HTTP ${r.status}`);
        return again();
      }
      if (SAFARI && !this.whole && code === MediaError.MEDIA_ERR_SRC_NOT_SUPPORTED && size <= WHOLE_MOST) {
        this.reading = new AbortController();
        const { signal } = this.reading;
        const file = await fetch(`/video/${id}`, { signal });
        // Its answer isn't the video, but why there's none.
        if (!file.ok) return again();
        const blob = await file.blob();
        if (signal.aborted) return;
        this.whole = URL.createObjectURL(blob);
        this.video.src = this.whole;
        return;
      }
    } catch {
      if (this.id === id) again();
      return;
    }
    this.fail();
  }

  /** Asks for it again when it waits for bytes that don't come. */
  unstick(media) {
    const v = this.video;
    const waits = v.networkState === v.NETWORK_LOADING && v.readyState < v.HAVE_FUTURE_DATA;
    if (media.paused || !waits) {
      this.heard = performance.now();
    } else if (performance.now() - this.heard > STUCK_MS) {
      const { id } = this;
      this.id = null;
      this.load(id);
    }
  }

  /** For Debug. */
  debug() {
    if (!this.id) return { state: this.last ? "waiting" : "none", "last error": this.wrong };
    return {
      state: this.failed ? "can't play" : this.shows ? "playing" : "waiting",
      ...(this.failed ? {} : told(this.video)),
      "read whole first": this.whole && "yes",
      "waits for a touch": this.refused && "yes",
      "last error": this.wrong,
    };
  }

  /** Its sound, for Debug; `out`: the page's `AudioContext`. */
  debugSound(out) {
    const { media, quiet } = this.last ?? {};
    const off = !this.shows ? "no video plays"
      : media.muted ? "muted on the server"
      : quiet ? "everything is black on the server"
      : !this.sound ? "not switched on here" : null;
    return sound(this.shows ? this.video : null, off, out);
  }

  setSound(on) {
    this.sound = on;
    if (!this.last) return;
    this.loudness();
    this.play();
  }

  loudness() {
    const { media, quiet } = this.last;
    this.video.muted = !this.sound || media.muted || quiet;
    this.video.volume = Math.min(1, media.volume_pct / 100);
  }

  async play() {
    const { media } = this.last;
    if (media.paused || !media.played || this.video.ended || !this.video.paused) return;
    try {
      await this.video.play();
      this.refused = false;
    } catch (e) {
      this.refused = e.name === "NotAllowedError";
      // Not with sound, before a press on this page: silent, then.
      if (e.name !== "NotAllowedError" || !this.sound) return;
      this.sound = false;
      this.changed();
    }
  }

  /** Plays `media` of `screen` (or nothing) as the PC does at `now`, by its clock, without
      its sound while `quiet` (the panic button); whether it's in the picture. */
  follow(screen, media, now, quiet) {
    if (!media?.video || !screen) {
      this.stop();
      return false;
    }
    this.load(media.video);
    this.last = { screen, media, quiet };
    const v = this.video;
    // The PC lets go of a video paused for long, and no longer says where: it stays.
    const placed = media.played || (media.paused && this.shows);
    // The picture's still until the first frame is here, and until the PC plays it.
    this.shows = !this.failed && v.videoWidth > 0 && v.readyState >= v.HAVE_CURRENT_DATA && Boolean(placed);
    this.box.hidden = !this.shows;
    if (this.failed || !media.played) {
      v.pause();
      if (this.shows) this.place();
      return this.shows;
    }
    this.unstick(media);
    this.loudness();
    v.loop = media.looping;
    if (v.readyState >= v.HAVE_METADATA) this.keepUp(media, now);
    if (this.shows) this.place();
    return this.shows;
  }

  keepUp(media, now) {
    const v = this.video;
    const length = v.duration * 1000;
    const told = { ...media.played, length_ms: Number.isFinite(length) ? length : media.played.length_ms };
    const wanted = playedAt(told, media.looping, now);
    if (v.seeking) return;
    const seek = (ms) => {
      this.seekStarted = performance.now();
      v.currentTime = ms / 1000;
    };
    if (media.paused) {
      v.pause();
      if (Math.abs(v.currentTime * 1000 - wanted) > 50) seek(wanted);
      return;
    }
    const at = v.currentTime * 1000;
    const how = chase(at, wanted, told.length_ms, media.looping);
    // At its end both stand still; a short one started over is close to its end too.
    if (v.ended && wanted < told.length_ms / 2) how.seek = true;
    if (v.ended && !how.seek) return;
    if (how.seek) {
      // Some files don't say how long they are.
      const ahead = wanted + this.seekTook;
      const end = told.length_ms || Infinity;
      seek(media.looping && told.length_ms ? ahead % end : Math.min(ahead, end));
    }
    v.playbackRate = how.rate;
    this.play();
  }

  /** Lays it as the PC does: in the screen's rectangle in the drawing, cut at its edges. */
  place() {
    const { screen, media } = this.last;
    const { width: w, height: h } = screen;
    const v = this.video;
    const size = media.size ?? [v.videoWidth, v.videoHeight];
    const at = lay({ ...media, size }, w, h, screen.copy_of);
    const [kx, ky] = placeBox(this.box, this.svg, screen, ground(screen.live));
    Object.assign(v.style, {
      width: `${size[0]}px`, height: `${size[1]}px`,
      transform: `translate(${(at.x + at.w / 2) * kx}px, ${(at.y + at.h / 2) * ky}px) `
        + `scale(${at.sx * kx}, ${at.sy * ky}) rotate(${media.rotation_deg}deg) ${FLIPS[media.flip] ?? ""} `
        + "translate(-50%, -50%)",
    });
  }
}
