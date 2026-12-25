// face.js against what seraphim-core says (vectors.json, from tests/vectors.rs):
// node --test crates/seraphim-remote/web/face.test.mjs

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { createHash } from "node:crypto";
import { who, yaml, zone } from "./debug.js";
import { qr } from "./qr.js";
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

test("Debug names the browser and the system", () => {
  const chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36";
  assert.deepEqual(who(chrome), { browser: "Chrome 140.0.0.0", system: "Windows 10.0" });
  const hints = {
    platform: "Windows", platformVersion: "15.0.0",
    fullVersionList: [{ brand: "Google Chrome", version: "140.0.7339.80" }, { brand: "Not A;Brand", version: "99" }],
  };
  assert.deepEqual(who(chrome, hints), { browser: "Chrome 140.0.7339.80", system: "Windows 11" });
  assert.equal(who(`${chrome} Edg/140.0.1`).browser, "Edge 140.0.1");
  const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Mobile/15E148 Safari/604.1";
  assert.deepEqual(who(iphone), { browser: "Safari 18.5", system: "iOS 18.5" });
  const mac = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.5 Safari/605.1.15";
  assert.deepEqual(who(mac), { browser: "Safari 18.5", system: "macOS or iPadOS" });
  const android = "Mozilla/5.0 (Android 15; Mobile; rv:141.0) Gecko/141.0 Firefox/141.0";
  assert.deepEqual(who(android), { browser: "Firefox 141.0", system: "Android 15" });
  assert.deepEqual(who("curl/8"), { browser: "unknown", system: "unknown" });
});

test("Debug's text is YAML", () => {
  assert.equal(
    yaml([["when", "2026-12-25 13:39 +02:00"], ["pc", { address: "https://192.0.2.1:7420", name: 'a: "b"', none: null, empty: "" }], ["video", { state: "off", wrong: "12:01:02 error 4: x\ny" }], ["errors", {}]]),
    [
      "when: 2026-12-25 13:39 +02:00", "pc:", "  address: https://192.0.2.1:7420", '  name: "a: \\"b\\""',
      "video:", "  state: off", '  wrong: "12:01:02 error 4: x y"',
    ].join("\n"),
  );
  assert.deepEqual([zone(7200), zone(-12600), zone(0)], ["+02:00", "-03:30", "+00:00"]);
});

test("Debug's QR code", () => {
  // As zxing read it back, and a code of each of eleven other versions.
  const drawn = qr("x".repeat(700)).map((row) => row.map((on) => (on ? "#" : ".")).join("")).join("\n");
  assert.equal(drawn.indexOf("\n"), 89);
  assert.equal(
    createHash("sha256").update(drawn).digest("hex"),
    "38ef7aaa93585ce30ccbe89b33516b01dc8effb929c1d435508ec23d838379a6",
  );
  assert.equal(qr("x".repeat(2953)).length, 177);
  assert.equal(qr("x".repeat(2954)), null);
});
