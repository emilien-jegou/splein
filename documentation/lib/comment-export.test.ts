// Responsibility: Verifies comment Markdown ordering, grouping, and single-comment shape.

import assert from "node:assert/strict";
import { test } from "node:test";
import {
  formatCommentDocument,
  groupCommentsByPage,
  type CommentContext,
  type CommentPageMeta,
} from "./comment-export";
import type { DocComment } from "./comment-store";

const SETUP: CommentPageMeta = {
  page: "/docs/setup",
  group: "Get started",
  title: "Setup",
};
const TEXT: CommentPageMeta = {
  page: "/docs/text",
  group: "API",
  title: "Text",
};

function comment(
  id: string,
  page: string,
  value: Partial<DocComment> = {},
): DocComment {
  return {
    schemaVersion: 4,
    type: "issue",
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

function contexts(entries: Record<string, CommentContext>): Map<string, CommentContext> {
  return new Map(Object.entries(entries));
}

test("orders pages by the site map and keeps each page's comment order", () => {
  const comments = [
    comment("text-1", "/docs/text", { createdAt: 1 }),
    comment("setup-1", "/docs/setup", { createdAt: 2 }),
    comment("late-1", "/docs/unlisted", { createdAt: 3 }),
    comment("text-2", "/docs/text", { createdAt: 4 }),
  ];

  const groups = groupCommentsByPage(comments, [SETUP, TEXT]);

  assert.deepEqual(
    groups.map(({ page }) => page),
    ["/docs/setup", "/docs/text", "/docs/unlisted"],
  );
  assert.deepEqual(
    groups[1].comments.map(({ id }) => id),
    ["text-1", "text-2"],
  );
  assert.equal(groups[0].group, "Get started");
  assert.equal(groups[0].title, "Setup");
});

test("writes one page's comments under the group, page title and section headings", () => {
  const document = formatCommentDocument([
    comment("intro", "/docs/setup", {
      title: "setup",
      body: "test",
      anchor: { quote: "app.", prefix: "", suffix: "", locator: "" },
    }),
    comment("second", "/docs/setup", {
      title: "setup",
      body: "qqqqq",
      anchor: { quote: "e the pro", prefix: "", suffix: "", locator: "" },
    }),
    comment("third", "/docs/setup", {
      title: "setup",
      body: "Or else",
      anchor: { quote: "A riode app is two crates", prefix: "", suffix: "", locator: "" },
    }),
  ], [SETUP], contexts({
    intro: { section: "Intro" },
    second: { section: "Intro" },
    third: { section: "Create the project" },
  }));

  assert.equal(document, [
    "# Get started — Setup — `/docs/setup`",
    "## 1. Intro",
    "> app.",
    "test",
    "---",
    "## 2. Intro",
    "> e the pro",
    "qqqqq",
    "---",
    "## 3. Create the project",
    "> A riode app is two crates",
    "Or else",
  ].join("\n\n"));
});

test("a code block is fenced instead of quoted, and the view DSL reads as rust", () => {
  const source = [
    "// my_app/main.rs — the binary: engine configuration, nothing else",
    "use riode::prelude::*;",
    "",
    "fn main() {",
    "    App::config().run(|| my_app_ui::Page());",
    "}",
  ].join("\n");
  const document = formatCommentDocument([
    comment("code", "/docs/setup", {
      body: "Explain the config.",
      anchor: { quote: "// my_app/main.rsuse riode::prelude::*;", prefix: "", suffix: "", locator: "" },
    }),
  ], [SETUP], contexts({
    code: { section: "Intro", code: { language: "riode", source } },
  }));

  assert.equal(document, [
    "# Get started — Setup — `/docs/setup`",
    ["```rust", source, "```"].join("\n"),
    "Explain the config.",
  ].join("\n\n"));
});

test("a single comment needs no numbering", () => {
  const document = formatCommentDocument([
    comment("setup", "/docs/setup", {
      title: "Setup",
      body: "Use pnpm.",
      anchor: { quote: "npm install", prefix: "", suffix: "", locator: "" },
    }),
  ], [SETUP], contexts({ setup: { section: "Create the project" } }));

  assert.equal(document, [
    "# Get started — Setup — `/docs/setup`",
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
  ], [SETUP, TEXT]);

  assert.equal(document, [
    "# Documentation comments",
    "2 comments across 2 pages.",
    "## Get started — Setup — `/docs/setup`",
    "### 1.",
    "> npm install",
    "Use pnpm.",
    "## API — Text — `/docs/text`",
    "### 1.",
    "> Intro",
    "Fix the intro.",
  ].join("\n\n"));
});

test("no comments formats to nothing", () => {
  assert.equal(formatCommentDocument([], [SETUP]), "");
});
