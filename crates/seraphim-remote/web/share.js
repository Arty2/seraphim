// Share: this device's camera, or its screen, sent to the PC. The browser encodes it, as
// the PC's player takes it (core's share.rs has the units' layout); nothing is recorded.

/** The largest picture sent, and how often. */
const LONG = 1920;
const SHORT = 1080;
const FPS = 30;
/** Bits for each pixel, and what they come to at the least and the most, a second. */
const BITS_PER_PIXEL = 0.1;
const BITS = [1_000_000, 8_000_000];
const SOUND_BITS = 128_000;
/** A whole picture this often: a player starts at one. */
const WHOLE_EVERY_MS = 2000;
/** A screen that stands still gives no pictures: the last one goes again, and the PC knows it
    isn't lost. */
const AGAIN_AFTER_MS = 450;
const BEAT_MS = 500;
/** The small picture for the Show panel. */
const STILL_EVERY_MS = 1000;
const STILL_SIDE = 480;
/** Pictures wait no longer than this to be sent: past it, new ones are left out … */
const WAITING_MS = 250;
/** … and past this all go, and the next is a whole one. */
const STUCK_MS = 1500;
/** serve.rs' most is 2 MB. */
const MAX_BODY = 1_900_000;
const TRY_AGAIN_MS = 700;
/** An encoder that failed sooner than this won't do at all. */
const ENCODER_LASTS_MS = 3000;
/** The small one of a shared screen and the camera: how much of the picture's width and its height it takes at the most,
    and how far it is from the edges, of the shorter side. */
const CORNER = [0.25, 0.35];
const CORNER_GAP = 0.025;
/** A screen that gave no picture for this long stands still: the camera's own set the pace. */
const STANDS_MS = 60;
const ANSWER_MS = 8000;
/** Best first: high, main and baseline at a level that has 1080p30, then what's free. */
const CODECS = [["avc1.640028", "h264"], ["avc1.4d0028", "h264"], ["avc1.42e028", "h264"], ["vp8", "vp8"]];

// The same file is its own worker: only there do timers run on in a page that's out of sight.
if (typeof document === "undefined") setInterval(() => postMessage(0), BEAT_MS);

/** The size sent for a picture of `w` by `h`: no larger than 1080p, whichever way up; even, as
    encoders want. */
export function sizeFor(w, h) {
  const by = Math.min(1, LONG / Math.max(w, h), SHORT / Math.min(w, h));
  const even = (n) => Math.max(2, Math.round((n * by) / 2) * 2);
  return [even(w), even(h)];
}

/** As large as it gets within a box, its shape kept, in the middle of it. */
function fit(cw, ch, x, y, w, h) {
  const by = Math.min(w / cw, h / ch);
  return [x + (w - cw * by) / 2, y + (h - ch * by) / 2, cw * by, ch * by];
}

/** Where the screen and the camera (`cw` by `ch`) are in a picture as large as the screen, `w` by
    `h`: x, y, width and height of each. `layout` is the PC's (core's devices.rs). */
export function places(w, h, cw, ch, { place = "bottom-right", swapped = false } = {}) {
  const round = (box) => box.map(Math.round);
  if (place === "side") {
    const [left, right] = [[0, 0, w / 2, h], [w / 2, 0, w / 2, h]];
    return [round(fit(w, h, ...(swapped ? right : left))), round(fit(cw, ch, ...(swapped ? left : right)))];
  }
  const [sw, sh] = swapped ? [w, h] : [cw, ch];
  const by = Math.min((w * CORNER[0]) / sw, (h * CORNER[1]) / sh);
  const gap = Math.min(w, h) * CORNER_GAP;
  const [width, height] = [sw * by, sh * by];
  const small = round([
    place.endsWith("left") ? gap : w - gap - width, place.startsWith("top") ? gap : h - gap - height, width, height,
  ]);
  return swapped ? [small, round(fit(cw, ch, 0, 0, w, h))] : [[0, 0, w, h], small];
}

/** Draws a picture into `box`, turned clockwise by `turns` quarters: the box is as it looks then. */
function drawTurned(on, picture, [x, y, w, h], turns) {
  const [across, down] = turns % 2 ? [h, w] : [w, h];
  on.save();
  on.translate(x + w / 2, y + h / 2);
  on.rotate((turns * Math.PI) / 2);
  on.drawImage(picture, -across / 2, -down / 2, across, down);
  on.restore();
}

/** One body of units (core's share.rs, `units`), and those that didn't fit in it. */
export function pack(units, most = MAX_BODY) {
  let size = 0;
  let n = 0;
  while (n < units.length && (n === 0 || size + 9 + units[n].bytes.byteLength <= most)) {
    size += 9 + units[n].bytes.byteLength;
    n += 1;
  }
  const out = new Uint8Array(size);
  const view = new DataView(out.buffer);
  let at = 0;
  for (const u of units.slice(0, n)) {
    out[at] = u.kind;
    view.setUint32(at + 1, u.at >>> 0);
    view.setUint32(at + 5, u.bytes.byteLength);
    out.set(u.bytes, at + 9);
    at += 9 + u.bytes.byteLength;
  }
  return [out, units.slice(n)];
}

const PICTURE = 0;
const WHOLE = 1;
const SOUND = 2;

export const canCamera = () => typeof VideoEncoder !== "undefined" && !!navigator.mediaDevices?.getUserMedia;
/** No phone or tablet has it. */
export const canScreen = () => typeof VideoEncoder !== "undefined" && !!navigator.mediaDevices?.getDisplayMedia;

const KNOWN = { NotAllowedError: "denied", NotFoundError: "none" };
const endTracks = (stream) => stream?.getTracks().forEach((track) => { track.onended = null; track.stop(); });

const within = (ms) => AbortSignal.timeout?.(ms);

export class Sharing {
  /** `video` shows what's shared, or `both` does while the camera is over the screen, never
      turned: that's for the PC alone. `changed` is called when it starts, stops or changes. */
  constructor(video, both, changed) {
    this.video = video;
    this.both = both;
    /** The camera over the screen: its stream and its last picture. */
    this.corner = null;
    this.cornerTrouble = null;
    /** How the two are put together: the PC says. */
    this.layout = {};
    this.changed = changed;
    /** "camera", "screen", or none. */
    this.what = null;
    /** Why the last try failed: "denied", "none" or "failed". */
    this.trouble = null;
    this.asking = false;
    /** Another one for each start and stop: what an older one still waits for is let go. */
    this.turn = 0;
    this.canTurn = false;
    this.link = 0;
  }

  async camera() {
    await this.begin("camera", () => navigator.mediaDevices.getUserMedia({ video: this.lens() }));
  }

  async screen() {
    await this.begin("screen", () => navigator.mediaDevices.getDisplayMedia({
      video: { frameRate: { ideal: FPS, max: FPS }, width: { max: LONG }, height: { max: LONG } },
      // A shared tab's own, which then plays on the PC and not here too; no microphone.
      audio: {
        suppressLocalAudioPlayback: true, echoCancellation: false, noiseSuppression: false, autoGainControl: false,
      },
      systemAudio: "exclude",
      selfBrowserSurface: "exclude",
    }));
  }

  /** The back camera first: a phone shows what's before it. */
  lens(id) {
    const size = { width: { ideal: LONG }, height: { ideal: SHORT }, frameRate: { ideal: FPS } };
    return id ? { ...size, deviceId: { exact: id } } : { ...size, facingMode: { ideal: this.facing ?? "environment" } };
  }

  async begin(what, open) {
    if (this.asking) return;
    this.stop();
    const turn = this.turn;
    this.asking = true;
    this.trouble = null;
    this.changed();
    let stream = null;
    try {
      stream = await open();
      if (turn !== this.turn) throw new Error("stopped meanwhile");
      this.what = what;
      this.stream = stream;
      this.show();
      await this.encode(turn);
      this.look();
    } catch (e) {
      stream?.getTracks().forEach((track) => track.stop());
      if (turn === this.turn) {
        this.stop();
        // Its list of screens closed again without choosing isn't trouble.
        this.trouble = what === "screen" && e.name === "NotAllowedError" ? null : KNOWN[e.name] ?? "failed";
        this.why = e.message;
      }
    }
    if (turn === this.turn) this.asking = false;
    this.changed();
  }

  /** The PC's own word that the run is over needs no answer; else it's told (`tell`). */
  stop(tell = true) {
    const run = this.run;
    this.turn += 1;
    this.asking = false;
    endTracks(this.stream);
    this.letCorner();
    this.reader?.cancel().catch(() => {});
    this.listener?.cancel().catch(() => {});
    for (const encoder of [this.pictures, this.sound]) if (encoder && encoder.state !== "closed") encoder.close();
    this.last?.close();
    this.worker?.terminate();
    this.video.srcObject = null;
    Object.assign(this, {
      what: null, stream: null, reader: null, listener: null, pictures: null, sound: null, last: null, worker: null,
      run: null, format: null, waiting: [], canTurn: false, facing: undefined, slow: false, redraw: false,
      ground: null, canvas: null, cornerTrouble: null,
      // A body still on its way isn't the next one's to wait for.
      sending: undefined,
    });
    if (tell && run) this.end(run);
    this.changed();
  }

  end(run) {
    fetch("/share/stop", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ run }), keepalive: true,
    }).catch(() => {});
  }

  /** Nothing that waits is sent, nor any picture before the next whole one: it would need
      those left out. */
  drop() {
    this.waiting = [];
    this.whole = true;
    this.broken = true;
  }

  /** The link was lost: when it's back, the PC may be another Seraphim, that knows no run. */
  lost() {
    this.link += 1;
  }

  show() {
    this.video.srcObject = this.stream;
    this.video.play().catch(() => {});
    const [track] = this.stream.getVideoTracks();
    // The browser's own Stop, or a camera pulled out.
    track.onended = () => this.stop();
  }

  /** Whether there's another camera to turn to: known only once one was let. */
  async look() {
    const turn = this.turn;
    if (this.what !== "camera") return;
    const devices = await navigator.mediaDevices.enumerateDevices().catch(() => []);
    if (turn !== this.turn) return;
    this.canTurn = devices.filter((d) => d.kind === "videoinput").length > 1;
    this.changed();
  }

  /** The front camera for the back one and the other way round, or else the next one. */
  async turnCamera() {
    if (this.what !== "camera" || this.asking) return;
    const turn = this.turn;
    this.asking = true;
    const [old] = this.stream.getVideoTracks();
    const { facingMode, deviceId } = old.getSettings();
    let next = null;
    if (facingMode) {
      this.facing = facingMode === "environment" ? "user" : "environment";
    } else {
      const all = (await navigator.mediaDevices.enumerateDevices().catch(() => [])).filter((d) => d.kind === "videoinput");
      next = all[(all.findIndex((d) => d.deviceId === deviceId) + 1) % all.length]?.deviceId;
    }
    if (turn !== this.turn) return;
    // Phones open one at a time.
    old.onended = null;
    old.stop();
    this.reader?.cancel().catch(() => {});
    let stream = null;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: this.lens(next) });
    } catch (e) {
      if (turn !== this.turn) return;
      this.stop();
      this.trouble = "failed";
      this.why = e.message;
      this.changed();
      return;
    }
    if (turn !== this.turn) {
      stream.getTracks().forEach((track) => track.stop());
      return;
    }
    this.stream = stream;
    this.asking = false;
    this.show();
    this.encoder(turn);
    this.read(turn);
    this.changed();
  }

  async encode(turn) {
    const [track] = this.stream.getVideoTracks();
    const { width = 1280, height = 720 } = track.getSettings();
    const [w, h] = sizeFor(width, height);
    const setting = await this.pick(w, h);
    if (turn !== this.turn) throw new Error("stopped meanwhile");
    if (!setting) throw new Error("no encoder");
    const [heard] = this.stream.getAudioTracks();
    const sound = heard && typeof MediaStreamTrackProcessor !== "undefined" && typeof AudioEncoder !== "undefined"
      && (await AudioEncoder.isConfigSupported(Sharing.opus(48000, 2)).catch(() => null))?.supported;
    this.format = { codec: setting.name, width: w, height: h, sound: !!sound };
    await this.open(turn);
    this.setting = setting.config;
    this.encoder(turn);
    this.worker = new Worker("/share.js", { type: "module" });
    this.worker.onmessage = () => this.beat(turn);
    this.stilled = 0;
    this.read(turn);
    if (sound) this.listen(turn, heard);
    this.send(turn);
  }

  /** A new encoder, for each camera: one may refuse to go on with another's pictures. */
  encoder(turn) {
    if (this.pictures && this.pictures.state !== "closed") this.pictures.close();
    this.size = null;
    this.whole = true;
    this.made = performance.now();
    this.pictures = new VideoEncoder({
      output: (chunk) => this.add(turn, chunk.type === "key" ? WHOLE : PICTURE, chunk),
      // One that went on for a while is worth another try: a graphics chip may let go of it.
      error: (e) => {
        if (turn !== this.turn) return;
        if (performance.now() - this.made < ENCODER_LASTS_MS && this.redraw) return this.broke(turn, e);
        // Not every one takes a camera's pictures as they are.
        this.redraw = true;
        this.encoder(turn);
      },
    });
  }

  static opus(sampleRate, numberOfChannels) {
    return { codec: "opus", sampleRate, numberOfChannels, bitrate: SOUND_BITS };
  }

  config(codec, width, height) {
    const bitrate = Math.min(BITS[1], Math.max(BITS[0], width * height * FPS * BITS_PER_PIXEL));
    const config = { codec, width, height, bitrate, framerate: FPS, latencyMode: "realtime" };
    // With each whole picture's parameters in it.
    return codec.startsWith("avc1") ? { ...config, avc: { format: "annexb" } } : config;
  }

  async pick(w, h) {
    for (const [codec, name] of CODECS) {
      const config = this.config(codec, w, h);
      const can = await VideoEncoder.isConfigSupported(config).catch(() => null);
      if (can?.supported) return { name, config };
    }
    return null;
  }

  /** A new run on the PC. */
  async open(turn) {
    const got = await fetch("/share/start", {
      method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(this.format), signal: within(ANSWER_MS),
    });
    if (!got.ok) throw Object.assign(new Error(`start answered ${got.status}`), { status: got.status });
    const { run } = await got.json();
    if (turn !== this.turn) {
      // Nobody else knows of this run.
      this.end(run);
      throw new Error("stopped meanwhile");
    }
    this.run = run;
    this.opened = this.link;
    this.drop();
  }

  broke(turn, e) {
    if (turn !== this.turn) return;
    this.stop();
    this.trouble = "failed";
    this.why = e.message;
    this.changed();
  }

  // --- Pictures ---

  /** Each picture as it comes: straight from the camera where the browser can, as that goes on
      in a page that's out of sight; else as the page shows it. */
  async read(turn) {
    const { stream } = this;
    const [track] = stream.getVideoTracks();
    if (typeof MediaStreamTrackProcessor === "undefined") {
      const next = () => {
        if (turn !== this.turn || stream !== this.stream) return;
        if (this.video.videoWidth) this.take(this.video, this.video.videoWidth, this.video.videoHeight);
        this.video.requestVideoFrameCallback(next);
      };
      this.video.requestVideoFrameCallback(next);
      return;
    }
    const reader = new MediaStreamTrackProcessor({ track, maxBufferSize: 1 }).readable.getReader();
    this.reader = reader;
    try {
      for (;;) {
        const { value: frame, done } = await reader.read();
        if (done) return;
        if (turn === this.turn && stream === this.stream) this.take(frame, frame.displayWidth, frame.displayHeight);
        frame.close();
      }
    } catch (e) {
      if (turn === this.turn && stream === this.stream) this.broke(turn, e);
    }
  }

  /** Encodes `picture`, drawn over where it's too large or turned: a phone's may lie on its
      side, and only say so. */
  take(picture, width, height) {
    const turns = this.what === "camera" ? this.turns : 0;
    const [w, h] = turns % 2 ? sizeFor(height, width) : sizeFor(width, height);
    if (this.corner) {
      this.lay(picture, w, h);
      this.screenAt = performance.now();
      this.compose();
      return;
    }
    const as = { timestamp: Math.round(performance.now() * 1000) };
    const plain = !turns && !this.redraw && picture instanceof VideoFrame && !picture.rotation && !picture.flip
      && picture.codedWidth === w && picture.codedHeight === h;
    let frame;
    if (plain) {
      frame = new VideoFrame(picture, as);
    } else {
      const canvas = this.sheet(w, h);
      drawTurned(canvas.getContext("2d", { alpha: false }), picture, [0, 0, w, h], turns);
      frame = new VideoFrame(canvas, as);
    }
    this.last?.close();
    this.last = frame;
    this.put(frame, w, h);
  }

  /** A canvas out of sight, for what's sent where that isn't what's shown. */
  sheet(w, h) {
    this.canvas ??= document.createElement("canvas");
    if (this.canvas.width !== w || this.canvas.height !== h) Object.assign(this.canvas, { width: w, height: h });
    return this.canvas;
  }

  // --- The camera over the screen ---

  /** Puts the camera in a corner of the shared screen, or takes it off again. */
  async toggleCorner() {
    if (this.what !== "screen" || this.asking) return;
    if (this.corner) {
      this.letCorner();
      // As it was, also where nothing on the screen moves.
      if (this.ground) this.compose();
      this.ground = null;
      this.changed();
      return;
    }
    const turn = this.turn;
    this.asking = true;
    this.cornerTrouble = null;
    this.changed();
    let stream;
    try {
      stream = await navigator.mediaDevices.getUserMedia({
        video: { width: { ideal: 1280 }, height: { ideal: 720 }, frameRate: { ideal: FPS }, facingMode: { ideal: "user" } },
      });
    } catch (e) {
      if (turn !== this.turn) return;
      this.asking = false;
      this.cornerTrouble = KNOWN[e.name] ?? "failed";
      this.why = e.message;
      this.changed();
      return;
    }
    if (turn !== this.turn) return endTracks(stream);
    this.asking = false;
    const corner = { stream, picture: null, size: null, reader: null };
    this.corner = corner;
    // Pulled out, or stopped in the browser.
    stream.getVideoTracks()[0].onended = () => { if (this.corner === corner) this.toggleCorner(); };
    if (this.last) this.lay(this.last, this.last.displayWidth, this.last.displayHeight);
    this.readCorner(corner);
    this.changed();
  }

  /** The camera is let go. */
  letCorner() {
    const { corner } = this;
    if (!corner) return;
    this.corner = null;
    endTracks(corner.stream);
    corner.reader?.cancel().catch(() => {});
    corner.picture?.close?.();
    // Its picture doesn't stay in the page either.
    this.both.width = 0;
  }

  async readCorner(corner) {
    const [track] = corner.stream.getVideoTracks();
    const came = (picture, ...size) => {
      Object.assign(corner, { picture, size });
      if (this.ground && !(performance.now() - this.screenAt < STANDS_MS)) this.compose();
    };
    if (typeof MediaStreamTrackProcessor === "undefined") {
      const video = document.createElement("video");
      Object.assign(video, { muted: true, playsInline: true, srcObject: corner.stream });
      const next = () => {
        if (this.corner !== corner) return;
        if (video.videoWidth) came(video, video.videoWidth, video.videoHeight);
        video.requestVideoFrameCallback(next);
      };
      video.requestVideoFrameCallback(next);
      video.play().catch(() => {});
      return;
    }
    corner.reader = new MediaStreamTrackProcessor({ track, maxBufferSize: 1 }).readable.getReader();
    try {
      for (;;) {
        const { value: frame, done } = await corner.reader.read();
        if (done) return;
        if (this.corner !== corner) return frame.close();
        corner.picture?.close();
        came(frame, frame.displayWidth, frame.displayHeight);
      }
    } catch {
      // It ended with its track.
    }
  }

  /** Keeps the screen by itself, for the camera's next pictures to go over. */
  lay(picture, w, h) {
    this.ground ??= document.createElement("canvas");
    if (this.ground.width !== w || this.ground.height !== h) Object.assign(this.ground, { width: w, height: h });
    this.ground.getContext("2d", { alpha: false }).drawImage(picture, 0, 0, w, h);
  }

  /** How far the PC has the camera turned, clockwise, in quarters. */
  get turns() {
    return (this.layout.turns ?? 0) % 4;
  }

  /** The PC's own choice of how the two are put together, seen at once. */
  place(layout) {
    const same = ["place", "swapped", "turns"].every((k) => layout?.[k] === this.layout[k]);
    this.layout = layout ?? {};
    if (!same && this.corner && this.ground) this.compose();
  }

  /** The screen, and the camera with it if there is one, as one picture: as the PC has it turned
      to be sent, and as it is to be shown here. */
  compose() {
    const { ground, corner, both, turns } = this;
    const [w, h] = [ground.width, ground.height];
    if (both.width !== w || both.height !== h) Object.assign(both, { width: w, height: h });
    this.arrange(both, 0);
    let sent = both;
    if (corner?.picture && turns) this.arrange(sent = this.sheet(w, h), turns);
    const frame = new VideoFrame(sent, { timestamp: Math.round(performance.now() * 1000) });
    this.last?.close();
    this.last = frame;
    this.put(frame, w, h);
    if (!corner) both.width = 0;
  }

  /** Draws the two on `canvas`, the camera turned by `turns` quarters. */
  arrange(canvas, turns) {
    const { ground, corner } = this;
    const [w, h] = [canvas.width, canvas.height];
    const on = canvas.getContext("2d", { alpha: false });
    if (corner?.picture) {
      const [cw, ch] = turns % 2 ? [...corner.size].reverse() : corner.size;
      const [screen, camera] = places(w, h, cw, ch, this.layout);
      on.fillRect(0, 0, w, h);
      // The small one over the large one.
      const both = [[ground, screen, 0], [corner.picture, camera, turns]];
      for (const [what, box, by] of this.layout.swapped ? both.reverse() : both) drawTurned(on, what, box, by);
    } else {
      on.drawImage(ground, 0, 0);
    }
  }

  put(frame, w, h) {
    const now = performance.now();
    this.took = now;
    const oldest = this.sending ?? this.waiting[0]?.since;
    this.slow = (oldest !== undefined && now - oldest > WAITING_MS) || this.pictures.encodeQueueSize > 2;
    if (this.slow) return;
    if (this.size !== `${w} ${h}`) {
      this.size = `${w} ${h}`;
      this.pictures.configure({ ...this.config(this.setting.codec, w, h) });
      this.whole = true;
    }
    if (this.pictures.state !== "configured") return;
    const keyFrame = this.whole || now - this.wholeAt >= WHOLE_EVERY_MS;
    if (keyFrame) this.wholeAt = now;
    this.whole = false;
    try {
      this.pictures.encode(frame, { keyFrame });
    } catch (e) {
      this.broke(this.turn, e);
    }
  }

  beat(turn) {
    if (turn !== this.turn || !this.run) return;
    // A screen that stands still gave its only picture before anyone read it.
    if (!this.last && this.video.videoWidth) this.take(this.video, this.video.videoWidth, this.video.videoHeight);
    if (turn !== this.turn || !this.last) return;
    const now = performance.now();
    if (now - this.took >= AGAIN_AFTER_MS) {
      const again = new VideoFrame(this.last, { timestamp: Math.round(now * 1000) });
      this.last.close();
      this.last = again;
      this.put(again, again.displayWidth, again.displayHeight);
    }
    if (turn === this.turn && now - this.stilled >= STILL_EVERY_MS - BEAT_MS / 2) this.still(turn, now);
  }

  still(turn, now) {
    this.stilled = now;
    const { displayWidth: w, displayHeight: h } = this.last;
    const by = Math.min(1, STILL_SIDE / Math.max(w, h));
    const canvas = document.createElement("canvas");
    Object.assign(canvas, { width: Math.max(1, Math.round(w * by)), height: Math.max(1, Math.round(h * by)) });
    canvas.getContext("2d").drawImage(this.last, 0, 0, canvas.width, canvas.height);
    canvas.toBlob((jpeg) => {
      if (turn !== this.turn || !jpeg || this.stillSends) return;
      this.stillSends = true;
      fetch(`/share/still/${this.run}`, {
        method: "POST", headers: { "Content-Type": "image/jpeg" }, body: jpeg, signal: within(ANSWER_MS),
      }).catch(() => {}).then(() => { this.stillSends = false; });
    }, "image/jpeg", 0.7);
  }

  // --- Sound ---

  async listen(turn, track) {
    const reader = new MediaStreamTrackProcessor({ track }).readable.getReader();
    this.listener = reader;
    let [ahead, made] = [0, ""];
    try {
      for (;;) {
        const { value: data, done } = await reader.read();
        if (done) return;
        if (turn !== this.turn) return data.close();
        const as = `${data.sampleRate} ${data.numberOfChannels}`;
        if (as !== made) {
          if (this.sound) this.sound.close();
          // Its own clock may be another than the pictures': both go by the page's.
          ahead = performance.now() - (data.timestamp + data.duration) / 1000;
          const from = ahead;
          this.sound = new AudioEncoder({
            output: (chunk) => this.add(turn, SOUND, chunk, from),
            // The pictures go on without.
            error: () => {},
          });
          this.sound.configure(Sharing.opus(data.sampleRate, data.numberOfChannels));
          made = as;
        }
        if (this.sound.state === "configured") this.sound.encode(data);
        data.close();
      }
    } catch {
      // It ended with its track.
    }
  }

  // --- Sending ---

  add(turn, kind, chunk, ahead = 0) {
    if (turn !== this.turn || !this.run) return;
    if (kind === WHOLE) this.broken = false;
    if (kind === PICTURE && this.broken) return;
    const bytes = new Uint8Array(chunk.byteLength);
    chunk.copyTo(bytes);
    this.waiting.push({ kind, at: Math.max(0, Math.round(chunk.timestamp / 1000 + ahead)), bytes, since: performance.now() });
    this.more?.();
  }

  /** One body after another, each all that waits: in order, and never more than one on its way. */
  async send(turn) {
    while (turn === this.turn) {
      if (!this.waiting.length) {
        await new Promise((go) => { this.more = go; });
        continue;
      }
      if (performance.now() - this.waiting[0].since > STUCK_MS) {
        this.drop();
        continue;
      }
      const [body, rest] = pack(this.waiting);
      this.waiting = rest;
      this.sending = performance.now();
      let status = 0;
      try {
        const got = await fetch(`/share/send/${this.run}/${this.corner ? "both" : this.what}`, {
          method: "POST", headers: { "Content-Type": "application/octet-stream" }, body, signal: within(ANSWER_MS),
        });
        status = got.status;
        if (got.ok && (await got.json()).whole) this.whole ||= performance.now() - this.wholeAt > TRY_AGAIN_MS;
        this.trip = performance.now() - this.sending;
        this.sent = (this.sent ?? 0) + body.byteLength;
      } catch {
        // Tried again below.
      }
      this.sending = undefined;
      if (turn !== this.turn) return;
      if (status === 200) {
        // It knows the run, whatever became of the link.
        this.opened = this.link;
        continue;
      }
      if (status === 409 && this.link !== this.opened) {
        // Seraphim started again meanwhile.
        try {
          await this.open(turn);
          continue;
        } catch (e) {
          if (turn !== this.turn) return;
          if (e.status) return this.stop(false);
        }
      } else if (status) {
        // This device shares from another page now, or may not any more; or it was at fault.
        return this.stop(status !== 409);
      }
      this.lost();
      this.drop();
      await new Promise((go) => { setTimeout(go, TRY_AGAIN_MS); });
      this.drop();
    }
  }

  /** For Debug. */
  debug() {
    if (!this.what) return { state: this.trouble ?? "nothing", why: this.trouble && this.why };
    return {
      state: this.what,
      size: this.size?.replace(" ", " x "),
      codec: this.setting?.codec,
      "turned on the PC": this.turns > 0 && `${this.turns * 90} deg`,
      camera: this.what === "screen" ? (this.corner ? "over it" : this.cornerTrouble ?? "no") : undefined,
      sound: this.format?.sound ? "yes" : "no",
      "round trip": this.trip && `${Math.round(this.trip)} ms`,
      sent: this.sent && `${(this.sent / 1e6).toFixed(1)} MB`,
      "left out": this.slow ? "yes, the link is slow" : "no",
    };
  }
}
