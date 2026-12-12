// Responsibility: Resolves comment sections, code blocks and reading order from page DOM.

import { findAnchor, type DocComment } from "./comment-store";
import type { CommentContext } from "./comment-export";

export type ResolvedComments = {
  /** Reading order: every page's comments top to bottom. */
  ordered: DocComment[];
  contexts: Map<string, CommentContext>;
};

const HEADINGS = "h1,h2,h3,h4,h5,h6";

/** The current page is already in the document; any other page is fetched as
 *  the static HTML it is, so its anchors can be placed without a visit. */
async function articleFor(
  page: string,
  pathname: string,
): Promise<ParentNode | null> {
  if (page === pathname) {
    return document.querySelector<HTMLElement>("[data-comment-content]");
  }
  try {
    const response = await fetch(page, { headers: { Accept: "text/html" } });
    if (!response.ok) return null;
    const html = await response.text();
    const parsed = new DOMParser().parseFromString(html, "text/html");
    return parsed.querySelector<HTMLElement>("[data-comment-content]");
  } catch {
    return null;
  }
}

/** The heading the comment sits under; the page's opening paragraph, before
 *  the first heading, is its intro. */
function sectionFor(anchor: HTMLElement, root: ParentNode): string {
  const headings = Array.from(root.querySelectorAll<HTMLElement>(HEADINGS));
  const heading = headings
    .filter((candidate) =>
      candidate === anchor
      || !!(candidate.compareDocumentPosition(anchor) & Node.DOCUMENT_POSITION_FOLLOWING)
    )
    .at(-1);
  return heading?.textContent?.trim() || "Intro";
}

/** The docs render each code line as a div inside one pre, so line text has
 *  to be rejoined here; a plain pre already carries its own newlines. */
function codeText(pre: HTMLElement): string {
  const children = Array.from(pre.children);
  const lines = children.filter((child) => child.tagName === "DIV");
  if (lines.length > 0 && lines.length === children.length) {
    return lines.map((line) => line.textContent ?? "").join("\n");
  }
  return pre.textContent ?? "";
}

function codeFor(anchor: HTMLElement): CommentContext["code"] {
  const block = anchor.closest<HTMLElement>("[data-code-block]");
  if (!block) return undefined;
  const pre = block.tagName === "PRE"
    ? block
    : block.querySelector<HTMLElement>("pre");
  if (!pre) return undefined;
  return {
    language: block.dataset.codeLanguage ?? pre.dataset.codeLanguage ?? "",
    source: codeText(pre),
  };
}

function describe(anchor: HTMLElement, root: ParentNode): CommentContext {
  return { section: sectionFor(anchor, root), code: codeFor(anchor) };
}

/** Resolves every comment against its page's DOM, in parallel across pages.
 *  A page that cannot be read keeps its comments, ordered as they were
 *  written; the rest are ordered by where their anchors sit in the article. */
export async function resolveComments(
  comments: readonly DocComment[],
  pathname: string,
): Promise<ResolvedComments> {
  const groups = new Map<string, DocComment[]>();
  for (const comment of comments) {
    const group = groups.get(comment.page);
    if (group) group.push(comment);
    else groups.set(comment.page, [comment]);
  }

  const contexts = new Map<string, CommentContext>();
  const ordered = await Promise.all(
    [...groups.values()].map(async (pageComments) => {
      const root = await articleFor(pageComments[0].page, pathname);
      if (!root) {
        return [...pageComments].sort(
          (a, b) => a.createdAt - b.createdAt || a.id.localeCompare(b.id),
        );
      }
      const anchors = new Map(pageComments.map((comment) => [
        comment.id,
        findAnchor(comment.anchor, root),
      ]));
      for (const comment of pageComments) {
        const anchor = anchors.get(comment.id);
        if (anchor) contexts.set(comment.id, describe(anchor, root));
      }
      return [...pageComments].sort((a, b) => {
        const aAnchor = anchors.get(a.id);
        const bAnchor = anchors.get(b.id);
        if (aAnchor && bAnchor) {
          const position = aAnchor.compareDocumentPosition(bAnchor);
          if (position & Node.DOCUMENT_POSITION_FOLLOWING) return -1;
          if (position & Node.DOCUMENT_POSITION_PRECEDING) return 1;
        } else if (aAnchor) {
          return -1;
        } else if (bAnchor) {
          return 1;
        }
        return a.createdAt - b.createdAt || a.id.localeCompare(b.id);
      });
    }),
  );

  return { ordered: ordered.flat(), contexts };
}
