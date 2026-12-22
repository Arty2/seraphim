// A screen's desktop, live from the PC, behind the drawn screen (draw.js). The PC sends it
// as one film without an end; Media Source Extensions play it as it comes. An iPhone has
// them by another name.

import { placeBox, silentVideo } from "./video.js";

const Source = globalThis.ManagedMediaSource ?? globalThis.MediaSource;

/** It's asked for again this long after it ended or didn't come. */
const RETRY_MS = 1500;
/** Seconds behind the newest picture: further, it jumps there; further than `late`, it
    plays a little faster. */
const BEHIND = { far: 1, late: 0.3, at: 0.1, faster: 1.1 };
/** Seconds of the film kept behind, and how much more before they're let go. */
const KEPT = { behind: 5, more: 10 };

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
    if (!id) {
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
    let url = null;
    try {
      if (!Source) throw new Unplayable();
      const r = await fetch(`/live/${this.id}`, { signal: going.signal });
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
        this.shows = true;
        this.box.hidden = false;
        this.place();
        this.changed();
      });
      this.video = video;
      this.box.append(video);
      const opened = new Promise((done) => { source.addEventListener("sourceopen", done, { once: true }); });
      video.src = url;
      await opened;
      const buffer = source.addSourceBuffer(kind);
      // One listener each, however long it plays.
      let waits = null;
      buffer.addEventListener("updateend", () => waits?.done());
      buffer.addEventListener("error", () => waits?.bad(new Unplayable()));
      const settled = () => new Promise((done, bad) => { waits = { done, bad }; });
      const reader = r.body.getReader();
      for (;;) {
        const { done, value } = await reader.read();
        if (done || going.signal.aborted) break;
        const added = settled();
        buffer.appendBuffer(value);
        await added;
        if (going.signal.aborted) break;
        this.keepUp(video, buffer);
        const from = buffer.buffered.length ? buffer.buffered.start(0) : 0;
        if (video.currentTime - from > KEPT.behind + KEPT.more) {
          const gone = settled();
          buffer.remove(from, video.currentTime - KEPT.behind);
          await gone;
        }
      }
    } catch (e) {
      if (going.signal.aborted) return;
      this.failed = e instanceof Unplayable;
    } finally {
      if (url) URL.revokeObjectURL(url);
      going.abort();
    }
    if (this.going !== going) return;
    // Over: the desktop was covered, or the link went. The next state says which.
    this.clear();
    this.changed();
    if (this.failed) return;
    this.retry = setTimeout(() => this.id && this.start(), RETRY_MS);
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
  }
}
