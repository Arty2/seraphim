// node --test crates/seraphim-remote/web/share.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";

// The page's own half: without a document it would be its worker.
globalThis.document = {};
const { pack, sizeFor } = await import("./share.js");

test("a picture is no larger than 1080p, whichever way up, and even", () => {
  assert.deepEqual(sizeFor(3840, 2160), [1920, 1080]);
  assert.deepEqual(sizeFor(1080, 1920), [1080, 1920]);
  assert.deepEqual(sizeFor(2160, 3840), [1080, 1920]);
  assert.deepEqual(sizeFor(3440, 1440), [1920, 804]);
  assert.deepEqual(sizeFor(1365, 767), [1366, 768]);
  assert.deepEqual(sizeFor(1, 1), [2, 2]);
});

test("units are packed as the PC reads them, up to a body's length", () => {
  const unit = (kind, at, ...bytes) => ({ kind, at, bytes: Uint8Array.from(bytes) });
  const [body, rest] = pack([unit(1, 256, 97, 98), unit(2, 5, 99)]);
  assert.deepEqual([...body], [1, 0, 0, 1, 0, 0, 0, 0, 2, 97, 98, 2, 0, 0, 0, 5, 0, 0, 0, 1, 99]);
  assert.equal(rest.length, 0);
  // One too long by itself goes alone: the PC says no, and the next starts over.
  assert.deepEqual(pack([unit(0, 1, 1, 2, 3), unit(0, 2, 4)], 12).map((x) => x.length), [12, 1]);
  assert.deepEqual(pack([unit(0, 1, 1, 2, 3)], 5)[0].length, 12);
});
