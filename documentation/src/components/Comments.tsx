"use client";

// Responsibility: Renders the documentation comment entry points and dialog surfaces.

import { useEffect } from "react";
import { AnimatePresence } from "motion/react";
import { highlightQuote, unwrapHighlights } from "@/lib/comment-highlights";
import type { DocComment } from "@/lib/comment-store";
import { useArticleSelection } from "../hooks/useArticleSelection";
import { useCommentableHover } from "../hooks/useCommentableHover";
import { useCommentInteractions } from "../hooks/useCommentInteractions";
import CommentComposer from "./CommentComposer";
import CommentTrigger from "./CommentTrigger";
import CommentSectionMarker from "./CommentSectionMarker";
import CommentsPanel from "./CommentsPanel";

export default function Comments({ pathname }: { pathname: string }) {
  const interaction = useCommentInteractions(pathname);
  const { editor, panel } = interaction;
  const [selection, setSelection] = useArticleSelection(editor.draft !== null);
  const hovered = useCommentableHover(editor.draft !== null || selection !== null);

  useEffect(() => {
    const openFromTopBar = (event: Event) => {
      const opener = (event as CustomEvent<HTMLElement>).detail;
      if (opener) editor.rememberOpener(opener);
      panel.open(true);
    };
    window.addEventListener("riode:open-comments", openFromTopBar);
    return () => window.removeEventListener("riode:open-comments", openFromTopBar);
  }, [editor, panel.open]);

  useEffect(() => {
    if (!panel.isOpen) return;
    const content = document.querySelector<HTMLElement>("[data-comment-content]");
    if (!content) return;
    const closeOnContentClick = (event: MouseEvent) => {
      if (!(event.target instanceof Element) || event.target.closest("[data-comment-composer]")) return;
      if (content.contains(event.target)) panel.close();
    };
    document.addEventListener("click", closeOnContentClick);
    return () => document.removeEventListener("click", closeOnContentClick);
  }, [panel.close, panel.isOpen]);

  useEffect(() => {
    const article = document.querySelector<HTMLElement>("[data-comment-content]");
    if (!article) return;
    unwrapHighlights(article);
    const activeComments = [
      ...interaction.comments.filter((comment) =>
        comment.page === pathname && comment.anchor.kind !== "section"
      ),
    ];
    const draft = editor.draft;
    if (
      draft?.isNew
      && draft.anchor.kind !== "section"
      && !activeComments.some((comment) => comment.id === draft.id)
    ) {
      activeComments.push({
        ...draft,
        id: draft.clientKey,
        createdAt: Date.now(),
        updatedAt: Date.now(),
        schemaVersion: 2,
      } as DocComment);
    }
    activeComments.forEach((comment) => highlightQuote(article, comment, (source) => {
        editor.edit(comment, source);
      }));
    return () => unwrapHighlights(article);
  }, [editor.draft?.clientKey, editor.draft?.isNew, editor.edit, interaction.comments, pathname]);

  return (
    <>
      {interaction.status === "ready" && interaction.comments
        .filter((comment) => comment.page === pathname && comment.anchor.kind === "section")
        .map((comment) => (
          <CommentSectionMarker
            key={comment.id}
            comment={comment}
            onEdit={editor.edit}
          />
        ))}
      {!editor.draft && interaction.status === "ready" && selection && (
        <AnimatePresence initial={false}>
          <CommentTrigger
            key="selection-trigger"
            reference={selection.reference}
            anchor={selection.anchor}
            variant="selection"
            onActivate={(source, anchor) => {
              editor.create(anchor, source, selection.range);
              setSelection(null);
            }}
          />
        </AnimatePresence>
      )}
      {!editor.draft && interaction.status === "ready" && !selection && hovered && (
        <AnimatePresence initial={false}>
          <CommentTrigger
            key="hover-trigger"
            reference={hovered.target}
            anchor={hovered.anchor}
            variant="section"
            onHoverChange={hovered.updatePreview}
            onActivate={(source, anchor) => {
              const range = document.createRange();
              range.selectNodeContents(hovered.target);
              editor.create(anchor, source, range);
            }}
          />
        </AnimatePresence>
      )}
      <AnimatePresence initial={false}>
        {editor.draft && editor.reference && interaction.status === "ready" && (
          <CommentComposer
            key={editor.draft.clientKey}
            reference={editor.reference}
            opener={editor.opener}
            body={editor.draft.body}
            onBodyChange={editor.updateBody}
            onDismiss={() => void editor.close()}
          />
        )}
      </AnimatePresence>
      {editor.draft?.anchor.kind === "section"
        && editor.draft.isNew
        && editor.reference
        && interaction.status === "ready"
        && !interaction.comments.some((comment) => comment.id === editor.draft?.id) && (
          <CommentSectionMarker
            key={editor.draft.clientKey}
            comment={{
              ...editor.draft,
              id: editor.draft.clientKey,
              createdAt: Date.now(),
              updatedAt: Date.now(),
              schemaVersion: 2,
            } as DocComment}
            onEdit={editor.edit}
          />
        )}

      {interaction.comments.length > 0 && (
        <span className="pointer-events-none fixed right-[18px] top-[14px] z-30 grid h-4 min-w-4 place-items-center rounded-full border border-[#101011] bg-[#EBEAE6] px-1 text-[10px] text-[#101011]">
          {interaction.comments.length}
        </span>
      )}

      <AnimatePresence>
        {panel.isOpen && (
          <CommentsPanel
            comments={interaction.comments}
            pathname={pathname}
            loadError={interaction.error !== null}
            onEdit={(comment, focus) => {
              editor.edit(comment, focus);
            }}
            onDelete={interaction.removeComment}
            onGoTo={(comment) => {
              interaction.navigate(comment);
            }}
          />
        )}
      </AnimatePresence>
    </>
  );
}
