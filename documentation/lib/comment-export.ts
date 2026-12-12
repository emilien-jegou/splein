// Responsibility: Formats stored documentation comments as Markdown grouped by page.

import type { DocComment } from "./comment-store";

/** A page's place in the site map: the sidebar group and the page title. */
export type CommentPageMeta = {
  page: string;
  title?: string;
  group?: string;
};

export type CommentPageRef = string | CommentPageMeta;

/** What the article DOM adds to a stored comment: the heading it sits under,
 *  and, when it anchors a code block, the block itself. */
export type CommentContext = {
  section?: string;
  code?: { language: string; source: string };
};

export type CommentPage = {
  page: string;
  title: string;
  group?: string;
  comments: DocComment[];
};

const UNRANKED = Number.MAX_SAFE_INTEGER;

function pageTitle(
  comments: readonly DocComment[],
  page: string,
  metaTitle?: string,
): string {
  const title = metaTitle?.trim()
    || comments.find((comment) => comment.title.trim())?.title.trim();
  return title || page.split("/").filter(Boolean).at(-1) || "Documentation";
}

function pageMeta(entry: CommentPageRef): CommentPageMeta {
  return typeof entry === "string" ? { page: entry } : entry;
}

/** Groups comments by page, in the site's navigation order; pages the order
 *  does not name follow, alphabetically. A page's comments keep the order
 *  they arrive in, so callers decide what "top to bottom" means there. */
export function groupCommentsByPage(
  comments: readonly DocComment[],
  pages: readonly CommentPageRef[],
): CommentPage[] {
  const groups = new Map<string, DocComment[]>();
  comments.forEach((comment) => {
    const page = groups.get(comment.page);
    if (page) page.push(comment);
    else groups.set(comment.page, [comment]);
  });
  const metas = new Map<string, CommentPageMeta>();
  pages.forEach((entry) => {
    const meta = pageMeta(entry);
    if (!metas.has(meta.page)) metas.set(meta.page, meta);
  });
  const rank = new Map([...metas.keys()].map((page, index) => [page, index]));
  const position = (page: string) => rank.get(page) ?? UNRANKED;
  return [...groups.entries()]
    .sort(([a], [b]) => position(a) - position(b) || a.localeCompare(b))
    .map(([page, pageComments]) => {
      const meta = metas.get(page);
      return {
        page,
        title: pageTitle(pageComments, page, meta?.title),
        group: meta?.group,
        comments: pageComments,
      };
    });
}

function quote(value: string): string {
  return value
    .trim()
    .split("\n")
    .map((line) => `> ${line}`)
    .join("\n");
}

/** The docs' view! DSL is Rust to every Markdown renderer, so its fence says
 *  `rust`; a block with no language stays a bare fence. */
function codeFence({ language, source }: { language: string; source: string }): string {
  const name = language.trim();
  const fence = name.toLowerCase() === "riode" ? "rust" : name;
  return ["```" + fence, source.replace(/\n+$/, ""), "```"].join("\n");
}

function formatComment(
  comment: DocComment,
  index: number,
  numbered: boolean,
  level: 2 | 3,
  context?: CommentContext,
): string {
  const blocks: string[] = [];
  if (numbered) {
    const section = context?.section?.trim();
    blocks.push(section
      ? `${"#".repeat(level)} ${index + 1}. ${section}`
      : `${"#".repeat(level)} ${index + 1}.`);
  }
  if (context?.code) {
    blocks.push(codeFence(context.code));
  } else {
    const selected = comment.anchor.quote.trim();
    if (selected) blocks.push(quote(selected));
  }
  blocks.push(comment.body.trim() || "_No comment text._");
  return blocks.join("\n\n");
}

/** `Get started — Setup — \`/docs/setup\``: the sidebar group, the page title,
 *  then the path the agent needs to open. */
function pageHeading(page: CommentPage): string {
  const title = [page.group?.trim(), page.title].filter(Boolean).join(" — ");
  return `${title} — \`${page.page}\``;
}

function countLine(comments: number, pages: number): string {
  return `${comments} comment${comments === 1 ? "" : "s"} across ${pages} page${pages === 1 ? "" : "s"}.`;
}

/** One Markdown document for the selected comments. All comments on one page
 *  read under that page's heading; several pages get a page heading each, in
 *  `pages` order, with their comments in the order they were passed. */
export function formatCommentDocument(
  comments: readonly DocComment[],
  pages: readonly CommentPageRef[],
  contexts?: ReadonlyMap<string, CommentContext>,
): string {
  const groups = groupCommentsByPage(comments, pages);
  if (groups.length === 0) return "";
  const single = groups.length === 1;
  const heading = single
    ? `# ${pageHeading(groups[0])}`
    : ["# Documentation comments", countLine(comments.length, groups.length)].join("\n\n");
  const numbered = comments.length > 1;
  const sections = groups.map((group) => {
    const body = group.comments
      .map((comment, index) =>
        formatComment(comment, index, numbered, single ? 2 : 3, contexts?.get(comment.id))
      )
      .join("\n\n---\n\n");
    return single ? body : [`## ${pageHeading(group)}`, body].join("\n\n");
  });
  return [heading, ...sections].join("\n\n");
}
