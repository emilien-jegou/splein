// Responsibility: Formats stored documentation comments as Markdown grouped by page.

import type { DocComment } from "./comment-store";

export type CommentPage = {
  page: string;
  title: string;
  comments: DocComment[];
};

const UNRANKED = Number.MAX_SAFE_INTEGER;

function pageTitle(comments: readonly DocComment[], page: string): string {
  const title = comments.find((comment) => comment.title.trim())?.title.trim();
  return title || page.split("/").filter(Boolean).at(-1) || "Documentation";
}

/** Groups comments by page, in the site's navigation order; pages the order
 *  does not name follow, alphabetically. A page's comments keep the order
 *  they arrive in, so callers decide what "top to bottom" means there. */
export function groupCommentsByPage(
  comments: readonly DocComment[],
  pageOrder: readonly string[],
): CommentPage[] {
  const groups = new Map<string, DocComment[]>();
  comments.forEach((comment) => {
    const page = groups.get(comment.page);
    if (page) page.push(comment);
    else groups.set(comment.page, [comment]);
  });
  const rank = new Map(pageOrder.map((page, index) => [page, index]));
  const position = (page: string) => rank.get(page) ?? UNRANKED;
  return [...groups.entries()]
    .sort(([a], [b]) => position(a) - position(b) || a.localeCompare(b))
    .map(([page, pageComments]) => ({
      page,
      title: pageTitle(pageComments, page),
      comments: pageComments,
    }));
}

function quote(value: string): string {
  return value
    .trim()
    .split("\n")
    .map((line) => `> ${line}`)
    .join("\n");
}

function formatComment(comment: DocComment, index: number, numbered: boolean): string {
  const blocks: string[] = [];
  if (numbered) blocks.push(`### ${index + 1}`);
  const selected = comment.anchor.quote.trim();
  if (selected) blocks.push(quote(selected));
  blocks.push(comment.body.trim() || "_No comment text._");
  return blocks.join("\n\n");
}

function countLine(comments: number, pages: number): string {
  return `${comments} comment${comments === 1 ? "" : "s"} across ${pages} page${pages === 1 ? "" : "s"}.`;
}

/** One Markdown document for the selected comments. All comments on one page
 *  read under that page's title; several pages get a page heading each, in
 *  `pageOrder`, with their comments in the order they were passed. */
export function formatCommentDocument(
  comments: readonly DocComment[],
  pageOrder: readonly string[],
): string {
  const pages = groupCommentsByPage(comments, pageOrder);
  if (pages.length === 0) return "";
  const single = pages.length === 1;
  const heading = single
    ? `# ${pages[0].title} — \`${pages[0].page}\``
    : ["# Documentation comments", countLine(comments.length, pages.length)].join("\n\n");
  const numbered = comments.length > 1;
  const sections = pages.map((group) => {
    const body = group.comments
      .map((comment, index) => formatComment(comment, index, numbered))
      .join("\n\n---\n\n");
    return single ? body : [`## ${group.title} — \`${group.page}\``, body].join("\n\n");
  });
  return [heading, ...sections].join("\n\n");
}
