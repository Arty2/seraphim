// face.js against what seraphim-core says (vectors.json, from tests/vectors.rs):
// node --test crates/seraphim-remote/web/face.test.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { WHITE, canTakeOff, cuts, face, ground, ink, lay, parseAspect, parseTyped, preview, running, visible } from "./face.js";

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
  const at = (change) => {
    const { x, y, w, h } = lay({ size: [400, 300], fit: "fit", size_pct: 100, offset: [0, 0], rotation_deg: 0, ...change }, 1600, 900);
    return [x, y, w, h].map(Math.round);
  };
  assert.deepEqual(at({}), [200, 0, 1200, 900]);
  assert.deepEqual(at({ size_pct: 50, offset: [10, -20] }), [510, 205, 600, 450]);
  assert.deepEqual(at({ fit: "cover" }), [0, -150, 1600, 1200]);
  assert.deepEqual(at({ fit: "stretch", size_pct: 50 }), [0, 0, 1600, 900]);
  assert.deepEqual(at({ fit: "tile", size_pct: 200 }), [400, 150, 800, 600]);
  assert.deepEqual(at({ rotation_deg: 90 }), [463, 0, 675, 900]);
});
