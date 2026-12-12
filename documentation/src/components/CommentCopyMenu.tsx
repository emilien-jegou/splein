"use client";

// Responsibility: Renders the context menu that copies documentation comments as Markdown.

import { useCallback, useMemo, type ReactNode } from "react";
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
} from "@/components/ui/context-menu";
import {
  DropdownSeparator,
  DropdownSub,
  DropdownSubContent,
  DropdownSubTrigger,
} from "@/components/ui/dropdown";
import { MenuItem } from "@/components/ui/menu-item";
import { copyToClipboard } from "@/lib/clipboard";
import { formatCommentDocument, type CommentPageMeta } from "@/lib/comment-export";
import { resolveComments } from "@/lib/comment-export-dom";
import { findAnchor, type DocComment } from "@/lib/comment-store";
import { useIcons } from "@/lib/icon-context";
import { SECTIONS, TOPICS } from "../sections";

// The site's reading order and page labels: comments in the copied document
// follow the sidebar, each page named the way the reader sees it.
const PAGES: CommentPageMeta[] = TOPICS.flatMap(({ group, topics }) =>
  topics.map(({ slug, section }) => ({
    page: `/docs/${slug}`,
    group,
    title: SECTIONS[section]?.title ?? section,
  })),
);
const LABEL_LENGTH = 48;

function labelFor(comment: DocComment): string {
  const source = comment.anchor.quote.trim() || comment.body.trim();
  const line = source.split("\n").find((value) => value.trim())?.trim() ?? "Comment";
  const short = line.length > LABEL_LENGTH ? `${line.slice(0, LABEL_LENGTH - 1)}…` : line;
  return `${comment.title || comment.page} · ${short}`;
}

/** The page being read is ordered by where its anchors sit in the article;
 *  every other page falls back to when its comments were written, which is
 *  the order a reader left them. */
function orderComments(comments: readonly DocComment[], pathname: string): DocComment[] {
  const root = typeof document === "undefined"
    ? null
    : document.querySelector<HTMLElement>("[data-comment-content]");
  const anchors = new Map(comments.map((comment) => [
    comment.id,
    comment.page === pathname && root ? findAnchor(comment.anchor, root) : null,
  ]));
  return [...comments].sort((a, b) => {
    if (a.page !== b.page) return a.page.localeCompare(b.page);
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
}

export default function CommentCopyMenu({
  comments,
  pathname,
  onCopied,
  children,
}: {
  comments: DocComment[];
  pathname: string;
  onCopied?: (count: number) => void;
  children: ReactNode;
}) {
  const icons = useIcons();
  const page = useMemo(
    () => comments.filter((comment) => comment.page === pathname),
    [comments, pathname],
  );
  const ordered = useMemo(() => orderComments(comments, pathname), [comments, pathname]);
  const copy = useCallback(async (selection: DocComment[]) => {
    if (selection.length === 0) return;
    const { ordered: readingOrder, contexts } = await resolveComments(selection, pathname);
    const markdown = formatCommentDocument(readingOrder, PAGES, contexts);
    if (markdown && await copyToClipboard(markdown)) onCopied?.(selection.length);
  }, [onCopied, pathname]);

  return (
    <ContextMenu>
      <ContextMenuTrigger className="contents">{children}</ContextMenuTrigger>
      <ContextMenuContent className="w-64">
        <MenuItem
          index={0}
          icon={icons.copy}
          label={`Copy page comments${page.length ? ` (${page.length})` : ""}`}
          disabled={page.length === 0}
          onSelect={() => void copy(page)}
        />
        <MenuItem
          index={1}
          icon={icons.copy}
          label={`Copy all comments${comments.length ? ` (${comments.length})` : ""}`}
          disabled={comments.length === 0}
          onSelect={() => void copy(ordered)}
        />
        <DropdownSeparator />
        <DropdownSub>
          <DropdownSubTrigger
            index={2}
            icon={icons.copy}
            label="Copy one comment…"
            disabled={comments.length === 0}
          />
          <DropdownSubContent className="w-80">
            {ordered.map((comment, index) => (
              <MenuItem
                key={comment.id}
                index={index}
                label={labelFor(comment)}
                onSelect={() => void copy([comment])}
              />
            ))}
          </DropdownSubContent>
        </DropdownSub>
      </ContextMenuContent>
    </ContextMenu>
  );
}
