// The displays' small pictures, for the layout: asked for one after the other, on one
// connection, as often as the device wants, and only while they're seen. The PC captures
// and sends nothing else (thumbs.rs), and nothing anew while a display stands still.

/** How many a second can be chosen; 0 for none. The PC makes 10 at most. */
export const RATES = [0, 1, 2, 5, 10];
/** Enough to see what's on a display, at next to no work for the PC and the device. */
const USUAL = 2;
/** How often it's looked whether any is wanted again. */
const IDLE_MS = 500;
/** One that takes longer is given up. */
const WAIT_MS = 5000;
/** Where this browser keeps the choice. */
const KEPT = "seraphim-rate";

/** A signal that ends a request after `ms`. `AbortSignal.timeout` isn't in a TV's older browser. */
export function within(ms) {
  const c = new AbortController();
  setTimeout(() => c.abort(new DOMException("no answer in time", "TimeoutError")), ms);
  return c.signal;
}

/** @returns what the browser kept; it may not keep anything (private windows). */
function kept() {
  try {
    const n = Number(localStorage.getItem(KEPT) ?? USUAL);
    return RATES.includes(n) ? n : USUAL;
  } catch {
    return USUAL;
  }
}

export class Thumbs {
  /** @param wanted gives the ids seen now; @param changed called when one is new. */
  constructor(wanted, changed) {
    this.fps = kept();
    this.wanted = wanted;
    this.changed = changed;
    /** By id: its address in this page and its tag. */
    this.have = new Map();
    this.#run();
  }

  url(id) {
    return this.have.get(id)?.url;
  }

  setRate(fps) {
    this.fps = fps;
    try {
      localStorage.setItem(KEPT, fps);
    } catch {
      // Not kept: the usual one next time.
    }
    if (!fps) this.#keep([]);
  }

  /** Lets go of the others: a still of what was there before must not come back. */
  #keep(ids) {
    for (const [id, { url }] of this.have) {
      if (ids.includes(id)) continue;
      URL.revokeObjectURL(url);
      this.have.delete(id);
    }
  }

  async #run() {
    for (;;) {
      const began = performance.now();
      const ids = this.fps ? this.wanted() : [];
      this.#keep(ids);
      for (const id of ids) await this.#get(id).catch(() => {});
      const every = ids.length ? 1000 / this.fps : IDLE_MS;
      // A slow link gets a rest too.
      const rest = Math.max(every - (performance.now() - began), 20);
      await new Promise((done) => setTimeout(done, rest));
    }
  }

  async #get(id) {
    const old = this.have.get(id);
    const headers = old ? { "If-None-Match": old.tag } : {};
    const a = await fetch(`/thumb/${id}/${this.fps || 1}`, { headers, signal: within(WAIT_MS) });
    if (a.status !== 200) return;
    const url = URL.createObjectURL(await a.blob());
    if (!this.fps) {
      URL.revokeObjectURL(url);
      return;
    }
    this.have.set(id, { url, tag: a.headers.get("ETag") });
    this.changed();
    if (old) URL.revokeObjectURL(old.url);
  }
}
