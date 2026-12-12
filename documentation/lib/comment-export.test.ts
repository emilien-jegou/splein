// Responsibility: Verifies comment Markdown ordering, grouping, and single-comment shape.

import assert from "node:assert/strict";
import { test } from "node:test";
import { formatCommentDocument, groupCommentsByPage } from "./comment-export";
import type { DocComment } from "./comment-store";

function comment(
  id: string,
  page: string,
  value: Partial<DocComment> = {},
): DocComment {
  return {
    schemaVersion: 2,
    id,
    page,
    title: page.split("/").at(-1) ?? page,
    body: "Body",
    anchor: { quote: "", prefix: "", suffix: "", locator: "" },
    createdAt: 1,
    updatedAt: 1,
    ...value,
  } as DocComment;
}

test("orders pages by the site map and keeps each page's comment order", () => {
  const comments = [
    comment("text-1", "/docs/text", { createdAt: 1 }),
    comment("setup-1", "/docs/setup", { createdAt: 2 }),
    comment("late-1", "/docs/unlisted", { createdAt: 3 }),
    comment("text-2", "/docs/text", { createdAt: 4 }),
  ];

  const groups = groupCommentsByPage(comments, ["/docs/setup", "/docs/text"]);

  assert.deepEqual(
    groups.map(({ page }) => page),
    ["/docs/setup", "/docs/text", "/docs/unlisted"],
  );
  assert.deepEqual(
    groups[1].comments.map(({ id }) => id),
    ["text-1", "text-2"],
  );
});

test("writes one page's comments under its title with numbered blocks", () => {
  const document = formatCommentDocument([
    comment("intro", "/docs/text", {
      title: "Text",
      body: "Fix the intro.",
      anchor: { quote: "Intro", prefix: "", suffix: "", locator: "" },
    }),
    comment("second", "/docs/text", {
      title: "Text",
      body: "Second note.",
    }),
  ], ["/docs/text"]);

  assert.equal(document, [
    "# Text — `/docs/text`",
    "### 1",
    "> Intro",
    "Fix the intro.",
    "---",
    "### 2",
    "Second note.",
  ].join("\n\n"));
});

test("a single comment needs no numbering", () => {
  const document = formatCommentDocument([
    comment("setup", "/docs/setup", {
      title: "Setup",
      body: "Use pnpm.",
      anchor: { quote: "npm install", prefix: "", suffix: "", locator: "" },
    }),
  ], ["/docs/setup"]);

  assert.equal(document, [
    "# Setup — `/docs/setup`",
    "> npm install",
    "Use pnpm.",
  ].join("\n\n"));
});

test("separates pages in navigation order with a page heading each", () => {
  const document = formatCommentDocument([
    comment("text", "/docs/text", {
      title: "Text",
      body: "Fix the intro.",
      anchor: { quote: "Intro", prefix: "", suffix: "", locator: "" },
    }),
    comment("setup", "/docs/setup", {
      title: "Setup",
      body: "Use pnpm.",
      anchor: { quote: "npm install", prefix: "", suffix: "", locator: "" },
    }),
  ], ["/docs/setup", "/docs/text"]);

  assert.equal(document, [
    "# Documentation comments",
    "2 comments across 2 pages.",
    "## Setup — `/docs/setup`",
    "### 1",
    "> npm install",
    "Use pnpm.",
    "## Text — `/docs/text`",
    "### 1",
    "> Intro",
    "Fix the intro.",
  ].join("\n\n"));
});

test("no comments formats to nothing", () => {
  assert.equal(formatCommentDocument([], ["/docs/setup"]), "");
});
