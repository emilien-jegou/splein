// Responsibility: Verifies dialog Tab containment and focus wrapping without a browser.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Window } from "happy-dom";
import { trapDialogTab } from "./useDialogFocus";

test("wraps Tab and Shift+Tab within the dialog", () => {
  const window = new Window();
  Object.assign(globalThis, { document: window.document });
  window.document.body.innerHTML = `
    <button id="outside">Outside</button>
    <section id="dialog">
      <button id="first">First</button>
      <button id="last">Last</button>
    </section>
  `;
  const dialog = window.document.querySelector("#dialog") as unknown as HTMLElement;
  const first = window.document.querySelector("#first") as unknown as HTMLButtonElement;
  const last = window.document.querySelector("#last") as unknown as HTMLButtonElement;
  const outside = window.document.querySelector("#outside") as unknown as HTMLButtonElement;

  last.focus();
  const forward = new window.KeyboardEvent("keydown", { key: "Tab", cancelable: true });
  trapDialogTab(dialog, forward as unknown as KeyboardEvent);
  assert.equal(forward.defaultPrevented, true);
  assert.equal(window.document.activeElement, first);

  first.focus();
  const backward = new window.KeyboardEvent("keydown", {
    key: "Tab",
    shiftKey: true,
    cancelable: true,
  });
  trapDialogTab(dialog, backward as unknown as KeyboardEvent);
  assert.equal(backward.defaultPrevented, true);
  assert.equal(window.document.activeElement, last);

  outside.focus();
  trapDialogTab(
    dialog,
    new window.KeyboardEvent("keydown", { key: "Tab", cancelable: true }) as unknown as KeyboardEvent,
  );
  assert.equal(window.document.activeElement, first);
  window.happyDOM.abort();
});
