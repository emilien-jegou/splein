// Responsibility: Verifies the right-swipe deletion threshold.

import assert from "node:assert/strict";
import { test } from "node:test";
import { shouldDeleteComment } from "./comment-gesture";

test("deletes after a deliberate rightward distance or flick", () => {
  assert.equal(shouldDeleteComment({ horizontalDistance: 96, horizontalVelocity: 0 }), true);
  assert.equal(shouldDeleteComment({ horizontalDistance: 12, horizontalVelocity: 700 }), true);
});

test("does not delete on a short drag or leftward swipe", () => {
  assert.equal(shouldDeleteComment({ horizontalDistance: 95, horizontalVelocity: 0 }), false);
  assert.equal(shouldDeleteComment({ horizontalDistance: -140, horizontalVelocity: -900 }), false);
});
