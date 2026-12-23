// A screen drawn from its state, as an SVG the size of the screen: sharp at any size.
// The layout is show::clock_art's, with this device's own font measured the same way.

import { BLACK, COLORS, WHITE, face, ground, ink, isClear, lay, marks, visible } from "./face.js";

const NS = "http://www.w3.org/2000/svg";
const FONT = '"Segoe UI", system-ui, -apple-system, Roboto, "Helvetica Neue", sans-serif';

// show.rs: CUE_MARK_PCT, CUE_MARK_STEP, LAP_PCT, LAP_GAP_PCT, PLUS_GAP_PARTS,
// COLON_SPACE, DIGITS_OF_WIDTH, DIGITS_OF_HEIGHT.
const MARK = 0.22;
const MARK_STEP = 0.55;
const LAP = 0.13;
const LAP_GAP = 0.9;
const PLUS_GAP = 0.1;
const COLON_SPACE = 0.1;
const OF_WIDTH = 0.96;
const OF_HEIGHT = 0.5;

const pen = document.createElement("canvas").getContext("2d");
let metrics = null;

/** The bold font's measures, in ems. */
function measure() {
  if (metrics) return metrics;
  const em = 200;
  pen.font = `700 ${em}px ${FONT}`;
  const of = (t) => {
    const m = pen.measureText(t);
    return {
      adv: m.width / em,
      ink: (m.actualBoundingBoxLeft + m.actualBoundingBoxRight) / em,
      left: -m.actualBoundingBoxLeft / em,
      // How far the ink's middle stands above the baseline.
      mid: (m.actualBoundingBoxAscent - m.actualBoundingBoxDescent) / 2 / em,
      top: m.actualBoundingBoxAscent / em,
    };
  };
  const cap = of("H").top;
  metrics = {
    cap,
    digit: Math.max(cap * 0.5, ...[..."0123456789"].map((d) => of(d).adv)),
    colon: of(":"),
    plus: of("+"),
  };
  return metrics;
}

function el(name, attributes, text) {
  const e = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attributes)) e.setAttribute(k, v);
  if (text !== undefined) e.textContent = text;
  return e;
}

const box = (r, fill) => el("rect", { x: r.x, y: r.y, width: r.w, height: r.h, fill });

const icon = (name, r, fill) => el("use", {
  href: `/icons.svg#${name}`, x: r.x, y: r.y, width: r.w, height: r.h, fill,
});

/** Where the clock's parts go in `area` (show::clock_art_in). */
function layout(chars, area) {
  const m = measure();
  const colonAdv = m.colon.ink + 2 * m.cap * COLON_SPACE;
  const row = chars.reduce((w, c) => w + (c === ":" ? colonAdv : m.digit), 0);
  const units = row + 2 * (m.plus.ink + m.cap * PLUS_GAP);
  const scale = Math.max(8 / m.cap, Math.min(area.w * OF_WIDTH / units, area.h * OF_HEIGHT / m.cap));
  const h = m.cap * scale;
  const above = h * MARK * 4 / 3;
  const y = area.y + Math.max(0, (area.h - (above + h * 1.85)) / 2) + above;
  const x = area.x + (area.w - row * scale) / 2;
  const top = y + h * 1.25;
  return {
    m, scale, h, x, y, colonAdv,
    line: { x: area.x, y: top, w: area.w, h: Math.max(12, Math.min(h * 2 / 3, area.y + area.h - top)) },
  };
}

/** A line of text in the middle of `r`, made smaller when it's too long. */
function line(text, r, fill, weight = 400) {
  const size = r.h * 0.75;
  pen.font = `${weight} 100px ${FONT}`;
  const wide = pen.measureText(text).width / 100;
  const fit = Math.min(size, r.w * OF_WIDTH / Math.max(wide, 0.01));
  return el("text", {
    x: r.x + r.w / 2, y: r.y + r.h / 2, "font-size": fit, "font-weight": weight, fill,
    "text-anchor": "middle", "dominant-baseline": "central",
  }, text);
}

function clock(layers, area, now, cues, paused) {
  const f = face(layers.clock, now);
  const chars = [...f.digits];
  const at = layout(chars, area);
  const { m, scale, h, y } = at;
  const color = ink(layers, COLORS[f.band]);
  const out = [];
  const glyph = (c, x, base) => el("text", { x, y: base, "font-size": scale, "font-weight": 700, fill: color }, c);
  let x = at.x;
  for (const c of chars) {
    if (c === ":") {
      if (f.colon) {
        out.push(glyph(":", x + (m.cap * COLON_SPACE - m.colon.left) * scale, y + h / 2 + m.colon.mid * scale));
      }
      x += at.colonAdv * scale;
    } else {
      const g = glyph(c, x + m.digit * scale / 2, y + h);
      g.setAttribute("text-anchor", "middle");
      out.push(g);
      x += m.digit * scale;
    }
  }
  if (f.plus) {
    const right = at.x - m.cap * PLUS_GAP * scale;
    out.push(glyph("+", right - (m.plus.left + m.plus.ink) * scale, y + h / 2 + m.plus.mid * scale));
  }
  const list = marks(layers.clock, f, cues);
  const side = h * MARK;
  const step = side * MARK_STEP;
  const from = area.x + (area.w - side - (list.length - 1) * step) / 2;
  list.forEach(([name, c], i) => {
    const r = { x: from + i * step, y: Math.max(area.y, y - side * 4 / 3), w: side, h: side };
    // Over the one before: the ground first, so that one doesn't show through.
    if (i > 0) out.push(el("circle", { cx: r.x + side / 2, cy: r.y + side / 2, r: side * 0.48, fill: ground(layers) }));
    out.push(icon(name, r, ink(layers, c)));
  });
  if (f.laps.length) {
    const tall = h * LAP;
    // As many as fit, newest first, then an ellipsis.
    pen.font = `700 100px ${FONT}`;
    const room = area.w * OF_WIDTH * 100 / (tall / m.cap);
    let text = f.laps[0];
    for (const lap of f.laps.slice(1)) {
      if (pen.measureText(`${text} / ${lap} / …`).width > room) {
        text += " / …";
        break;
      }
      text += ` / ${lap}`;
    }
    out.push(el("text", {
      x: area.x + area.w / 2, y: y - tall * LAP_GAP, "font-size": tall / m.cap,
      "font-weight": 700, fill: color, "text-anchor": "middle",
    }, text));
  }
  const text = f.paused ? paused : layers.message;
  if (text) out.push(line(text, at.line, color));
  return out;
}

/** What stands for media and patterns there's no still of. */
function named(layers, w, h, words) {
  const what = layers.pattern
    ? ["grid", words.pattern(layers.pattern)]
    : [layers.media.kind === "picture" ? "image" : "video", words.media(layers.media.kind)];
  const alone = layers.pattern || !(layers.clock || layers.message);
  const side = Math.min(w, h) * (alone ? 0.16 : 0.08);
  const fill = ink({ ...layers, timer_white: layers.media_white }, "#8c8c8c");
  if (!alone) {
    return [icon(what[0], { x: side / 2, y: side / 2, w: side, h: side }, fill)];
  }
  return [
    icon(what[0], { x: (w - side) / 2, y: h / 2 - side, w: side, h: side }, fill),
    line(what[1], { x: 0, y: h / 2 + side * 0.2, w, h: side * 0.6 }, fill),
  ];
}

let tiles = 0;

/** The media's still, lying as on the screen; for a video, whether it plays. */
function still(svg, media, w, h, url, of) {
  const at = lay(media, w, h, of);
  const [pw, ph] = media.size;
  const flip = { horizontal: "scale(-1 1)", vertical: "scale(1 -1)" }[media.flip] ?? "";
  const placed = (x, y) => {
    // The same element from draw to draw, so it isn't decoded every second.
    if (svg.still?.url !== url) {
      svg.still = { url, image: el("image", { href: url, preserveAspectRatio: "none" }) };
    }
    const { image } = svg.still;
    for (const [k, v] of Object.entries({ x: -pw / 2, y: -ph / 2, width: pw, height: ph })) image.setAttribute(k, v);
    const g = el("g", { transform: `translate(${x} ${y}) scale(${at.sx} ${at.sy}) rotate(${media.rotation_deg}) ${flip}` });
    g.append(image);
    return g;
  };
  const out = [];
  if (media.fit === "tile") {
    svg.tile ??= `tile-${tiles += 1}`;
    const p = el("pattern", { id: svg.tile, patternUnits: "userSpaceOnUse", x: at.x, y: at.y, width: at.w, height: at.h });
    p.append(placed(at.w / 2, at.h / 2));
    out.push(p, box({ x: 0, y: 0, w, h }, `url(#${svg.tile})`));
  } else {
    // A picture turned by an odd angle has black in its corners.
    if (media.rotation_deg % 90) out.push(box(at, BLACK));
    out.push(placed(at.x + at.w / 2, at.y + at.h / 2));
  }
  if (media.kind === "video") {
    const side = Math.min(w, h) * 0.08;
    out.push(
      el("circle", { cx: side, cy: side, r: side * 0.7, fill: BLACK, "fill-opacity": 0.6 }),
      icon(media.paused ? "pause" : "play", { x: side / 2, y: side / 2, w: side, h: side }, WHITE),
    );
  }
  return out;
}

const PLAIN = { black: BLACK, white: WHITE, gray: "#808080" };

/**
 * Draws a screen's layers into `svg`. `words`: {paused, pattern(name), media(kind)} and
 * picture(id), a still's address once it's here;
 * `desktop`: the color where nothing covers the desktop; `plays`: the media moves, or the
 * desktop does, behind `svg` (video.js, live.js), so there it's left clear.
 */
export function draw(svg, screen, layers, now, cues, words, desktop, plays = false) {
  const { width: w, height: h } = screen;
  svg.setAttribute("viewBox", `0 0 ${w} ${h}`);
  const all = { x: 0, y: 0, w, h };
  const out = [];
  if (layers.pattern) {
    const plain = PLAIN[layers.pattern];
    out.push(box(all, plain ?? "#202020"));
    const url = !plain && words.picture(layers.pattern_picture);
    if (url) {
      out.push(el("image", { href: url, x: 0, y: 0, width: w, height: h, preserveAspectRatio: "xMidYMid slice" }));
    } else if (!plain) {
      out.push(...named(layers, w, h, words));
    }
  } else if (isClear(layers)) {
    if (!plays) out.push(box(all, desktop));
  } else {
    const shows = layers.media || layers.clock || layers.message;
    if (!plays) out.push(box(all, shows ? ground(layers) : desktop));
    if (layers.media && !plays) {
      const url = layers.media.size && words.picture(layers.media.picture);
      out.push(...(url ? still(svg, layers.media, w, h, url, screen.copy_of) : named(layers, w, h, words)));
    }
    const area = visible(layers.mask, w, h);
    if (layers.clock) {
      out.push(...clock(layers, area, now, cues, words.paused));
    } else if (layers.message) {
      const { line: r } = layout([..."00:00"], area);
      out.push(line(layers.message, { ...r, y: area.y + (area.h - r.h) / 2 }, ink(layers, WHITE)));
    }
    if (layers.mask) {
      const c = layers.mask_white ? WHITE : BLACK;
      const right = area.x + area.w;
      const bottom = area.y + area.h;
      out.push(...[
        { x: 0, y: 0, w, h: area.y },
        { x: 0, y: bottom, w, h: h - bottom },
        { x: 0, y: area.y, w: area.x, h: area.h },
        { x: right, y: area.y, w: w - right, h: area.h },
      ].filter((r) => r.w > 0 && r.h > 0).map((r) => box(r, c)));
    }
  }
  // Black fades over everything, so it stays the same element from draw to draw.
  let black = svg.querySelector(".black");
  if (!black) {
    black = el("rect", { class: "black" });
  }
  black.setAttribute("width", w);
  black.setAttribute("height", h);
  let layer = svg.querySelector(".layers");
  if (!layer) {
    layer = el("g", { class: "layers", "font-family": FONT });
    svg.replaceChildren(layer, black);
  }
  layer.replaceChildren(...out);
  black.classList.toggle("on", screen.blackout);
}
