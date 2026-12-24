// A screen's desktop, live from the PC, behind the drawn screen (draw.js). The PC sends it
// as one film without an end; Media Source Extensions play it as it comes. An iPhone has
// them by another name.

import { placeBox, silentVideo } from "./video.js";

const Source = globalThis.ManagedMediaSource ?? globalThis.MediaSource;

/** It's asked for again this long after it ended or didn't come. */
const RETRY_MS = 1500;
/** Sooner when it had played this long: a display changed, say, and its film starts over. */
const AGAIN = { after: 5000, ms: 200 };
/** Nothing for this long is a lost link, which the browser may never say: the PC sends
    pictures all the time. The first takes longer than live.rs's WAIT at most. */
const QUIET_MS = { first: 15000, next: 5000 };
/** Seconds behind the newest picture: further, it jumps there; further than `late`, it
    plays a little faster. */
const BEHIND = { far: 1, late: 0.3, at: 0.1, faster: 1.1 };
/** Seconds of the film kept behind, and how much more before they're let go. */
const KEPT = { behind: 5, more: 10 };

/** A virtual screen's fits, as the page's styles call them. */
const FILLS = { cover: "cover", stretch: "fill" };

/** The browser can't play it, now or later. */
class Unplayable extends Error {}

export class Desktop {
  /** @param stage holds the drawn screen; @param changed called when it starts to show. */
  constructor(stage, changed) {
    this.svg = stage.querySelector("svg");
    this.box = document.createElement("span");
    this.box.className = "play desktop";
    this.box.hidden = true;
    stage.prepend(this.box);
    this.changed = changed;
    this.id = null;
    /** This device can't play it. */
    this.failed = false;
    this.shows = false;
    this.screen = null;
    addEventListener("pointerdown", () => this.video?.play().catch(() => {}));
    // Out of sight it isn't asked for: the PC encodes it only while it's watched.
    document.addEventListener("visibilitychange", () => {
      if (document.hidden) this.stop();
      this.changed();
    });
    new ResizeObserver(() => this.screen && this.place()).observe(this.svg);
  }

  stop() {
    clearTimeout(this.retry);
    this.going?.abort();
    this.going = null;
    this.id = null;
    this.screen = null;
    this.failed = false;
    this.clear();
  }

  clear() {
    this.shows = false;
    this.box.hidden = true;
    if (!this.video) return;
    this.video.removeAttribute("src");
    this.video.load();
    this.video.remove();
    this.video = null;
  }

  /** Shows `screen`'s desktop while there's one to show; whether it's in the picture. */
  follow(screen) {
    const id = screen?.desktop;
    if (!id || document.hidden) {
      this.stop();
      return false;
    }
    this.screen = screen;
    if (this.id !== id) {
      this.stop();
      this.screen = screen;
      this.id = id;
      this.start();
    }
    if (this.shows) this.place();
    return this.shows;
  }

  async start() {
    const going = new AbortController();
    this.going = going;
    const { signal } = going;
    let url = null;
    let began = null;
    let quiet = 0;
    const heard = (ms) => {
      clearTimeout(quiet);
      quiet = setTimeout(() => going.abort(), ms);
    };
    // What the page waits for of the browser: one thing at a time, by one listener each,
    // however long it plays. Once stopped it may never come: the wait ends then, too.
    let waits = null;
    const settled = () => new Promise((done, bad) => { waits = { done, bad }; });
    signal.addEventListener("abort", () => waits?.bad(signal.reason), { once: true });
    heard(QUIET_MS.first);
    try {
      if (!Source) throw new Unplayable();
      const r = await fetch(`/live/${this.id}`, { signal });
      if (!r.ok) throw new Error(r.status);
      const kind = r.headers.get("Content-Type");
      if (!Source.isTypeSupported(kind)) throw new Unplayable();
      const source = new Source();
      url = URL.createObjectURL(source);
      this.clear();
      const video = silentVideo();
      // An iPhone plays one of these only when it can't go to a TV.
      video.disableRemotePlayback = true;
      video.addEventListener("loadeddata", () => {
        if (this.video !== video) return;
        began = performance.now();
        this.shows = true;
        this.box.hidden = false;
        this.place();
        this.changed();
      });
      this.video = video;
      this.box.append(video);
      const opened = settled();
      source.addEventListener("sourceopen", () => waits.done(), { once: true });
      video.src = url;
      await opened;
      const buffer = source.addSourceBuffer(kind);
      buffer.addEventListener("updateend", () => waits.done());
      buffer.addEventListener("error", () => waits.bad(new Unplayable()));
      const reader = r.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done || signal.aborted) break;
        heard(QUIET_MS.next);
        const added = settled();
        buffer.appendBuffer(value);
        await added;
        this.keepUp(video, buffer);
        const from = buffer.buffered.length ? buffer.buffered.start(0) : 0;
        if (video.currentTime - from > KEPT.behind + KEPT.more) {
          const gone = settled();
          buffer.remove(from, video.currentTime - KEPT.behind);
          await gone;
        }
      }
    } catch (e) {
      // Not when it has played: then it can, and one piece was bad.
      if (this.going === going) this.failed = e instanceof Unplayable && began === null;
    } finally {
      clearTimeout(quiet);
      if (url) URL.revokeObjectURL(url);
      going.abort();
    }
    if (this.going !== going) return;
    // Over: the desktop was covered, or the link went. The next state says which.
    this.clear();
    this.changed();
    if (this.failed) return;
    const played = began !== null && performance.now() - began > AGAIN.after;
    this.retry = setTimeout(() => this.id && this.start(), played ? AGAIN.ms : RETRY_MS);
  }

  /** Stays near the newest picture. */
  keepUp(video, buffer) {
    const { buffered } = buffer;
    if (!buffered.length) return;
    const last = buffered.length - 1;
    const end = buffered.end(last);
    const behind = end - video.currentTime;
    if (behind > BEHIND.far || video.currentTime < buffered.start(last)) {
      video.currentTime = Math.max(buffered.start(last), end - BEHIND.at);
    }
    video.playbackRate = behind > BEHIND.late ? BEHIND.faster : 1;
    if (video.paused) video.play().catch(() => {});
  }

  place() {
    placeBox(this.box, this.svg, this.screen, "#000000");
    // The display's shape in the virtual screen's: a copy's fit goes for both.
    if (this.video) this.video.style.objectFit = FILLS[this.screen.fit] ?? "contain";
  }
}
