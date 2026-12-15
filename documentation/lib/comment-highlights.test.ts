// Responsibility: Verifies comment highlighting across inline text-node boundaries.

import assert from "node:assert/strict";
import { test } from "node:test";
import { Window } from "happy-dom";
import { highlightQuote, unwrapHighlights } from "./comment-highlights";
import type { DocComment } from "./comment-store";

test("highlights a quote spanning multiple inline text nodes", () => {
  const window = new Window();
  Object.assign(globalThis, {
    document: window.document,
    NodeFilter: window.NodeFilter,
  });
  window.document.body.innerHTML = "<article><p>Here <strong>is</strong> some text.</p></article>";
  const article = window.document.querySelector("article") as unknown as HTMLElement;
  const comment = {
    id: "inline-quote",
    page: "/docs/example",
    title: "Example",
    body: "A comment",
    anchor: { quote: "Here is some", prefix: "", suffix: "", locator: "" },
    createdAt: 1,
    updatedAt: 1,
    schemaVersion: 4,
    type: "issue",
  } as DocComment;
  let activatedSource: HTMLElement | null = null;

  assert.equal(highlightQuote(article, comment, (source) => {
    activatedSource = source;
  }), true);
  assert.equal(article.querySelectorAll("[data-comment-mark]").length, 3);
  assert.equal(article.textContent, "Here is some text.");
  article.querySelectorAll<HTMLElement>("[data-comment-mark]")[2].click();
  assert.equal(activatedSource, article.querySelector("[data-comment-mark]"));

  unwrapHighlights(article);
  assert.equal(article.querySelectorAll("[data-comment-mark]").length, 0);
  assert.equal(article.textContent, "Here is some text.");
  window.happyDOM.abort();
});
