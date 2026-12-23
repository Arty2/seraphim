// face.js against what seraphim-core says (vectors.json, from tests/vectors.rs):
// node --test crates/seraphim-remote/web/face.test.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import {
  WHITE, canTakeOff, chase, cuts, face, ground, ink, lay, length, parseAspect, parseTyped, playedAt,
  preview, running, visible,
} from "./face.js";

const v = JSON.parse(readFileSync(new URL("./vectors.json", import.meta.url), "utf8"));

test("the timer's face", () => {
  assert.ok(v.faces.length > 100);
  for (const c of v.faces) {
    const at = JSON.stringify([c.clock, c.now]);
    assert.deepEqual(face(c.clock, c.now), c.face, at);
    assert.equal(running(c.clock), c.running, at);
    assert.deepEqual([60, 300].map((s) => canTakeOff(c.clock, s, c.now)), c.takes_off, at);
  }
});

test("what a mask leaves showing", () => {
  for (const c of v.masks) {
    assert.deepEqual(visible(c.mask, c.w, c.h), c.visible, JSON.stringify(c));
    assert.equal(cuts(c.mask, c.w, c.h), c.cuts, JSON.stringify(c));
  }
});

test("Live and Preview, their ground and ink", () => {
  const look = (l) => ({ message: l.message, media: Boolean(l.media), ground: ground(l), ink: ink(l, WHITE) });
  for (const c of v.screens) {
    assert.deepEqual(look(c.screen.live), c.live);
    assert.deepEqual(look(preview(c.screen)), c.preview);
  }
});

test("a typed timer", () => {
  for (const c of v.typed) assert.deepEqual(parseTyped(c.typed), c.mode, JSON.stringify(c));
});

test("a typed shape", () => {
  for (const c of v.shapes) assert.deepEqual(parseAspect(c.typed), c.shape, JSON.stringify(c));
});

test("where the media lies", () => {
  const at = (change, of) => {
    const { x, y, w, h } = lay({ size: [400, 300], fit: "fit", size_pct: 100, offset: [0, 0], rotation_deg: 0, ...change }, 1600, 900, of);
    return [x, y, w, h].map(Math.round);
  };
  assert.deepEqual(at({}), [200, 0, 1200, 900]);
  assert.deepEqual(at({ size_pct: 50, offset: [10, -20] }), [510, 205, 600, 450]);
  assert.deepEqual(at({ fit: "cover" }), [0, -150, 1600, 1200]);
  assert.deepEqual(at({ fit: "stretch", size_pct: 50 }), [0, 0, 1600, 900]);
  assert.deepEqual(at({ fit: "tile", size_pct: 200 }), [400, 150, 800, 600]);
  assert.deepEqual(at({ rotation_deg: 90 }), [463, 0, 675, 900]);
  // On a virtual screen that follows a display twice its size.
  assert.deepEqual(at({ offset: [800, -20] }, [3200, 1800]), [600, -10, 1200, 900]);
  assert.deepEqual(at({ fit: "tile" }, [3200, 1800]), [700, 375, 200, 150]);
});

test("where a video is", () => {
  const played = { length_ms: 60000, at_ms: 50000, since_ms: 1000 };
  assert.equal(playedAt(played, false, 4000), 53000);
  assert.equal(playedAt(played, false, 90000), 60000);
  assert.equal(playedAt(played, true, 16000), 5000);
  assert.equal(playedAt(played, true, 0), 50000);
  assert.equal(playedAt({ ...played, since_ms: null }, true, 90000), 50000);
  assert.equal(playedAt({ ...played, length_ms: null }, true, 90000), 139000);
  // Counted on past its end (videos::Counted), then paused.
  assert.equal(playedAt({ length_ms: 60000, at_ms: 130000, since_ms: null }, true, 0), 10000);
  assert.deepEqual([0, 7900, 754000, 3723000].map(length), ["0:00", "0:07", "12:34", "1:02:03"]);
});

test("catching up with the PC's video", () => {
  const still = { seek: false, rate: 1 };
  assert.deepEqual(chase(5000, 5020, 60000, false), still);
  assert.deepEqual(chase(5000, 5100, 60000, false), { seek: false, rate: 1.05 });
  assert.deepEqual(chase(5100, 5000, 60000, false), { seek: false, rate: 0.95 });
  // Never so fast that it's seen.
  assert.equal(chase(5000, 6400, 60000, false).rate, 1.1);
  assert.ok(chase(5000, 7000, 60000, false).seek);
  assert.ok(chase(59990, 10, 60000, false).seek);
  assert.deepEqual(chase(59990, 10, 60000, true), still);
  assert.deepEqual(chase(10, 59990, 60000, true), still);
});
