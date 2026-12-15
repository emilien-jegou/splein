// Responsibility: Defines documentation comment schemas, persistence configuration, and text anchors.

import { Schema } from "effect";
import { defineStore, type ReadyStore } from "./indexed-db-store";
import { COMMENT_TYPES, CommentTypeSchema, type CommentType } from "./comment-type";

export { COMMENT_TYPES } from "./comment-type";
export type { CommentType } from "./comment-type";

const Anchor = Schema.Struct({
  quote: Schema.String,
  prefix: Schema.String,
  suffix: Schema.String,
  locator: Schema.String,
  kind: Schema.optionalKey(Schema.Literal("section")),
});

export type CommentAnchor = Schema.Schema.Type<typeof Anchor>;
const LegacyComment = Schema.Struct({
  schemaVersion: Schema.optionalKey(Schema.Literal(1)),
  id: Schema.String,
  page: Schema.String,
  title: Schema.String,
  body: Schema.String,
  anchor: Anchor,
  createdAt: Schema.Finite,
  updatedAt: Schema.Finite,
});

export class DocComment extends Schema.Class<DocComment>("riode/documentation/DocComment")({
  schemaVersion: Schema.Literal(4),
  id: Schema.String,
  page: Schema.String,
  title: Schema.String,
  body: Schema.String,
  type: CommentTypeSchema,
  anchor: Anchor,
  createdAt: Schema.Finite,
  updatedAt: Schema.Finite,
}) {}

export type ReadyCommentStore = ReadyStore<
  typeof DocComment,
  { readonly createdAt: true; readonly updatedAt: true }
>;

export const DocStore = defineStore(DocComment, {
  version: 4,
  createdAt: true,
  updatedAt: true,
  migrations: {
    1: (input) => {
      const legacy = Schema.decodeUnknownSync(LegacyComment)(input);
      return { ...legacy, schemaVersion: 2 };
    },
    2: (input) => ({ ...(input as Record<string, unknown>), schemaVersion: 3, type: "issue" }),
    3: (input) => {
      const comment = input as Record<string, unknown>;
      return {
        ...comment,
        schemaVersion: 4,
        type: COMMENT_TYPES.includes(comment.type as CommentType) ? comment.type : "issue",
      };
    },
  },
});

function locatorFor(node: Node): string {
  const parent = node.nodeType === Node.ELEMENT_NODE ? node as Element : node.parentElement;
  const block = parent?.closest<HTMLElement>(
    "[data-comment-text], p, li, blockquote, h1, h2, h3, h4, h5, h6, pre, table, thead, tr, td, th",
  );
  return block?.id ? `#${CSS.escape(block.id)}` : "";
}

export function makeAnchor(selection: Selection): CommentAnchor | null {
  if (!selection.rangeCount || selection.isCollapsed) return null;
  const range = selection.getRangeAt(0);
  const commonElement = range.commonAncestorContainer.nodeType === Node.ELEMENT_NODE
    ? range.commonAncestorContainer as Element
    : range.commonAncestorContainer.parentElement;
  const root = commonElement?.closest("[data-comment-content]");
  if (!root || !root.contains(range.startContainer) || !root.contains(range.endContainer)) return null;
  const quote = selection.toString().trim();
  if (!quote) return null;
  const before = range.cloneRange();
  before.selectNodeContents(root);
  before.setEnd(range.startContainer, range.startOffset);
  const after = range.cloneRange();
  after.selectNodeContents(root);
  after.setStart(range.endContainer, range.endOffset);
  return {
    quote,
    prefix: before.toString().slice(-80),
    suffix: after.toString().slice(0, 80),
    locator: locatorFor(range.startContainer),
  };
}

const COMMENTABLE_ANCHORS =
  "[data-comment-text], p, li, blockquote, h1, h2, h3, h4, h5, h6, pre, table, thead, tr, td, th";

export function makeAnchorForElement(element: HTMLElement): CommentAnchor | null {
  const root = element.closest<HTMLElement>("[data-comment-content]");
  if (!root || !root.contains(element)) return null;
  const quote = element instanceof HTMLTableElement
    ? tableQuote(element)
    : element.textContent?.trim() ?? "";
  if (!quote) return null;
  const before = document.createRange();
  before.selectNodeContents(root);
  before.setEnd(element, 0);
  const after = document.createRange();
  after.selectNodeContents(root);
  after.setStart(element, element.childNodes.length);
  return {
    quote,
    prefix: before.toString().slice(-80),
    suffix: after.toString().slice(0, 80),
    locator: element.id ? `#${CSS.escape(element.id)}` : "",
    kind: "section",
  };
}

export function findAnchor(anchor: CommentAnchor, root: ParentNode = document): HTMLElement | null {
  const candidates = Array.from(
    root.querySelectorAll<HTMLElement>(
      COMMENTABLE_ANCHORS,
    ),
  ).filter((candidate) => !candidate.closest("[data-comment-mark]"));
  const exactLocatorMatch = anchor.locator
    ? candidates.find((candidate) => candidate.matches(anchor.locator))
    : undefined;
  if (exactLocatorMatch) return exactLocatorMatch;
  const scores = new Map(candidates.map((candidate) => [
    candidate,
    contextScore(candidate.textContent ?? "", anchor),
  ]));
  const scored = candidates.flatMap((candidate) => {
    const score = scores.get(candidate) ?? 0;
    const containsCandidate = candidates.some((other) =>
      other !== candidate && candidate.contains(other)
      && (scores.get(other) ?? 0) >= score
    );
    return score > 0 && !containsCandidate
      ? [{ candidate, score, locatorMatch: !!anchor.locator && candidate.matches(anchor.locator) }]
      : [];
  });
  const bestScore = Math.max(...scored.map(({ score }) => score), 0);
  if (!bestScore) return null;
  const best = scored.filter(({ score }) => score === bestScore);
  if (best.length === 1) return best[0].candidate;
  const located = best.filter(({ locatorMatch }) => locatorMatch);
  return located.length === 1 ? located[0].candidate : null;
}

function tableQuote(table: HTMLTableElement) {
  return Array.from(table.rows, (row) =>
    Array.from(row.cells, (cell) => cell.textContent?.trim() ?? "").join(" | ")
  ).join("\n");
}

function contextScore(text: string, anchor: CommentAnchor): number {
  let index = text.indexOf(anchor.quote);
  let best = 0;
  while (index >= 0) {
    const before = text.slice(0, index);
    const after = text.slice(index + anchor.quote.length);
    let score = 1;
    for (let length = Math.min(24, anchor.prefix.length); length > 0; length -= 1) {
      if (before.endsWith(anchor.prefix.slice(-length))) {
        score += length;
        break;
      }
    }
    for (let length = Math.min(24, anchor.suffix.length); length > 0; length -= 1) {
      if (after.startsWith(anchor.suffix.slice(0, length))) {
        score += length;
        break;
      }
    }
    best = Math.max(best, score);
    index = text.indexOf(anchor.quote, index + 1);
  }
  return best;
}
