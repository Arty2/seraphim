// A QR code for Debug's text (ISO/IEC 18004), made on the device: it's wanted most when the
// PC doesn't answer. Bytes, error correction L (7 %: it's read off a clean screen), every
// version, up to 2953 bytes. The PC's own, for its address, is core/src/remote/qr.rs.

/** By version, from 1: the correction bytes of each block, and how many blocks. */
const CHECKS = [7, 10, 15, 20, 26, 18, 20, 24, 30, 18, 20, 24, 26, 30, 22, 24, 28, 30, 28, 28,
  28, 28, 30, 30, 26, 28, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30];
const BLOCKS = [1, 1, 1, 1, 1, 2, 2, 2, 2, 4, 4, 4, 4, 4, 6, 6, 6, 6, 7, 8,
  8, 9, 9, 10, 12, 12, 12, 13, 14, 15, 16, 17, 18, 19, 19, 20, 21, 22, 24, 25];

/** The light border the standard asks for, squares. */
export const QUIET = 4;

/** All the bytes version `v` holds, data and correction. */
function room(v) {
  let bits = (16 * v + 128) * v + 64;
  if (v >= 2) {
    const n = Math.floor(v / 7) + 2;
    bits -= (25 * n - 10) * n - 55;
    if (v >= 7) bits -= 36;
  }
  return bits >> 3;
}

/** Product in the field of 256 the standard uses. */
function times(a, b) {
  let p = 0;
  for (let i = 7; i >= 0; i -= 1) p = (p << 1) ^ ((p >> 7) * 0x11d) ^ (((b >> i) & 1) * a);
  return p;
}

/** The Reed–Solomon correction bytes of a block. */
function remainder(block, degree) {
  const generator = new Array(degree).fill(0);
  generator[degree - 1] = 1;
  let root = 1;
  for (let i = 0; i < degree; i += 1) {
    for (let j = 0; j < degree; j += 1) generator[j] = times(generator[j], root) ^ (generator[j + 1] ?? 0);
    root = times(root, 2);
  }
  const rest = new Array(degree).fill(0);
  for (const b of block) {
    const factor = b ^ rest.shift();
    rest.push(0);
    generator.forEach((g, i) => { rest[i] ^= times(g, factor); });
  }
  return rest;
}

/** The text's bytes with their mode, length and padding, corrected, in the order they're
    drawn; null when it's too long. */
function words(text) {
  const bytes = [...new TextEncoder().encode(text)];
  const head = (v) => (v < 10 ? 2 : 3);
  let v = 1;
  const data = () => room(v) - CHECKS[v - 1] * BLOCKS[v - 1];
  while (bytes.length + head(v) > data()) {
    v += 1;
    if (v > 40) return null;
  }
  // Four bits of mode, then the length, then the bytes: all half a byte off.
  const n = bytes.length;
  const halves = [4, ...(v < 10 ? [] : [n >> 12, (n >> 8) & 15]), (n >> 4) & 15, n & 15];
  for (const b of bytes) halves.push(b >> 4, b & 15);
  halves.push(0);
  const all = [];
  for (let i = 0; i < halves.length; i += 2) all.push((halves[i] << 4) | halves[i + 1]);
  for (let i = 0; all.length < data(); i += 1) all.push(i % 2 ? 0x11 : 0xec);

  const [count, checks] = [BLOCKS[v - 1], CHECKS[v - 1]];
  // The last blocks may be one byte longer.
  const short = Math.floor(all.length / count);
  const long = all.length % count;
  const blocks = [];
  for (let i = 0, at = 0; i < count; i += 1) {
    const size = short + (i >= count - long ? 1 : 0);
    blocks.push(all.slice(at, at + size));
    at += size;
  }
  const rests = blocks.map((b) => remainder(b, checks));
  const out = [];
  for (let i = 0; i <= short; i += 1) for (const b of blocks) if (i < b.length) out.push(b[i]);
  for (let i = 0; i < checks; i += 1) for (const r of rests) out.push(r[i]);
  return { v, out };
}

const MASKS = [
  (x, y) => (x + y) % 2, (x, y) => y % 2, (x) => x % 3, (x, y) => (x + y) % 3,
  (x, y) => (Math.floor(x / 3) + Math.floor(y / 2)) % 2, (x, y) => ((x * y) % 2) + ((x * y) % 3),
  (x, y) => (((x * y) % 2) + ((x * y) % 3)) % 2, (x, y) => (((x + y) % 2) + ((x * y) % 3)) % 2,
];

/** `value`'s bits followed by the rest of its division: how a code protects its format. */
function guarded(value, bits, divisor) {
  let rest = value;
  for (let i = 0; i < bits; i += 1) rest = (rest << 1) ^ ((rest >> (bits - 1)) * divisor);
  return (value << bits) | rest;
}

function draw({ v, out }, mask) {
  const size = 17 + 4 * v;
  const rows = Array.from({ length: size }, () => new Array(size).fill(null));
  const set = (x, y, on) => { rows[y][x] = Boolean(on); };
  for (let i = 0; i < size; i += 1) {
    set(6, i, i % 2 === 0);
    set(i, 6, i % 2 === 0);
  }
  for (const [cx, cy] of [[3, 3], [size - 4, 3], [3, size - 4]]) {
    for (let y = Math.max(0, cy - 4); y <= Math.min(size - 1, cy + 4); y += 1) {
      for (let x = Math.max(0, cx - 4); x <= Math.min(size - 1, cx + 4); x += 1) {
        const ring = Math.max(Math.abs(x - cx), Math.abs(y - cy));
        set(x, y, ring !== 2 && ring !== 4);
      }
    }
  }
  // Alignment patterns, on a grid but for the finders' corners.
  const n = v === 1 ? 0 : Math.floor(v / 7) + 2;
  const step = v === 32 ? 26 : Math.ceil((4 * v + 4) / (2 * n - 2)) * 2;
  const grid = Array.from({ length: n }, (_, i) => (i === 0 ? 6 : size - 7 - (n - 1 - i) * step));
  grid.forEach((cx, i) => grid.forEach((cy, j) => {
    if ((i === 0 && j === 0) || (i === 0 && j === n - 1) || (i === n - 1 && j === 0)) return;
    for (let y = -2; y <= 2; y += 1) {
      for (let x = -2; x <= 2; x += 1) set(cx + x, cy + y, Math.max(Math.abs(x), Math.abs(y)) !== 1);
    }
  }));
  // The level (L is 1) and the mask, twice, by the finders.
  const format = guarded((1 << 3) | mask, 10, 0x537) ^ 0x5412;
  for (let i = 0; i < 15; i += 1) {
    const on = (format >> i) & 1;
    if (i < 6) set(8, i, on);
    else if (i < 8) set(8, i + 1, on);
    else if (i === 8) set(7, 8, on);
    else set(14 - i, 8, on);
    if (i < 8) set(size - 1 - i, 8, on);
    else set(8, size - 15 + i, on);
  }
  set(8, size - 8, true);
  if (v >= 7) {
    const version = guarded(v, 12, 0x1f25);
    for (let i = 0; i < 18; i += 1) {
      const [a, b] = [size - 11 + (i % 3), Math.floor(i / 3)];
      set(a, b, (version >> i) & 1);
      set(b, a, (version >> i) & 1);
    }
  }
  // The data, in columns of two from the right, up and down in turn, past the timing column.
  let at = 0;
  let up = true;
  for (let right = size - 1; right > 0; right -= 2) {
    if (right === 6) right = 5;
    for (let i = 0; i < size; i += 1) {
      const y = up ? size - 1 - i : i;
      for (const x of [right, right - 1]) {
        if (rows[y][x] !== null) continue;
        const bit = (out[at >> 3] >> (7 - (at & 7))) & 1;
        set(x, y, bit !== (MASKS[mask](x, y) === 0 ? 1 : 0));
        at += 1;
      }
    }
    up = !up;
  }
  return rows;
}

/** The standard's four rules for a pattern that's hard to read; lower is better. */
function penalty(rows) {
  const n = rows.length;
  let score = 0;
  let dark = 0;
  for (const across of [true, false]) {
    for (let a = 0; a < n; a += 1) {
      let line = "";
      for (let b = 0; b < n; b += 1) line += (across ? rows[a][b] : rows[b][a]) ? "1" : "0";
      for (const [run] of line.matchAll(/0{5,}|1{5,}/g)) score += run.length - 2;
      for (const mark of ["10111010000", "00001011101"]) {
        for (let i = line.indexOf(mark); i >= 0; i = line.indexOf(mark, i + 1)) score += 40;
      }
      if (across) dark += line.replaceAll("0", "").length;
    }
  }
  for (let y = 0; y < n - 1; y += 1) {
    for (let x = 0; x < n - 1; x += 1) {
      const c = rows[y][x];
      if (c === rows[y][x + 1] && c === rows[y + 1][x] && c === rows[y + 1][x + 1]) score += 3;
    }
  }
  return score + 10 * Math.floor(Math.abs(dark * 20 - n * n * 10) / (n * n));
}

/** The code for `text`, in rows of squares, true where it's dark; null when it's too long. */
export function qr(text) {
  const w = words(text);
  if (!w) return null;
  const all = MASKS.map((_, mask) => draw(w, mask));
  const scores = all.map(penalty);
  return all[scores.indexOf(Math.min(...scores))];
}

/** Draws it on `canvas`, four pixels to a square; the page scales it, with `--whole` as how
    much wider it is than its squares alone. */
export function drawCode(canvas, rows) {
  const K = 4;
  canvas.width = canvas.height = (rows.length + 2 * QUIET) * K;
  canvas.style.setProperty("--whole", 1 + (2 * QUIET) / rows.length);
  const to = canvas.getContext("2d");
  to.fillStyle = "#fff";
  to.fillRect(0, 0, canvas.width, canvas.height);
  to.fillStyle = "#000";
  rows.forEach((row, y) => row.forEach((on, x) => on && to.fillRect((x + QUIET) * K, (y + QUIET) * K, K, K)));
}
