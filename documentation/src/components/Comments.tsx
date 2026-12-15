"use client";

// Responsibility: Renders the documentation comment entry points and dialog surfaces.

import { useEffect } from "react";
import { AnimatePresence } from "motion/react";
import { highlightQuote, unwrapHighlights } from "@/lib/comment-highlights";
import { findAnchor, type DocComment } from "@/lib/comment-store";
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
  const rememberOpener = editor.rememberOpener;
  const [selection, setSelection] = useArticleSelection(editor.draft !== null);
  const hovered = useCommentableHover(editor.draft !== null || selection !== null);

  useEffect(() => {
    const openFromTopBar = (event: Event) => {
      const opener = (event as CustomEvent<HTMLElement>).detail;
      if (opener) rememberOpener(opener);
      panel.open(true);
    };
    window.addEventListener("riode:open-comments", openFromTopBar);
    return () => window.removeEventListener("riode:open-comments", openFromTopBar);
  }, [panel.open, rememberOpener]);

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
        schemaVersion: 4,
      } as DocComment);
    }
    activeComments.forEach((comment) => highlightQuote(article, comment, (source) => {
        editor.edit(comment, source);
      }));
    return () => unwrapHighlights(article);
  }, [editor.draft?.clientKey, editor.draft?.isNew, editor.edit, interaction.comments, pathname]);

  const sectionGroups = new Map<string, DocComment[]>();
  interaction.comments
    .filter((comment) => comment.page === pathname && comment.anchor.kind === "section")
    .forEach((comment) => {
      const key = `${comment.anchor.locator}\u0000${comment.anchor.quote}`;
      sectionGroups.set(key, [...(sectionGroups.get(key) ?? []), comment]);
    });
  const activeSectionComments = editor.draft?.anchor.kind === "section"
    ? [...(sectionGroups.get(`${editor.draft.anchor.locator}\u0000${editor.draft.anchor.quote}`) ?? [])]
    : [];
  if (
    editor.draft?.anchor.kind === "section"
    && !activeSectionComments.some((comment) => comment.id === editor.draft?.id)
  ) {
    activeSectionComments.push({
      ...editor.draft,
      id: editor.draft.clientKey,
      createdAt: Date.now(),
      updatedAt: Date.now(),
      schemaVersion: 4,
    } as DocComment);
  }

  return (
    <>
      {interaction.status === "ready" && interaction.comments
        .filter((comment) => comment.page === pathname && comment.anchor.kind === "section")
        .filter((comment, index, comments) => comments.findIndex((candidate) =>
          candidate.anchor.locator === comment.anchor.locator
          && candidate.anchor.quote === comment.anchor.quote
        ) === index)
        .map((comment) => (
          <CommentSectionMarker
            key={`${comment.anchor.locator}:${comment.anchor.quote}`}
            comments={sectionGroups.get(`${comment.anchor.locator}\u0000${comment.anchor.quote}`) ?? [comment]}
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
            key={`hover-trigger-${hovered.key}`}
            reference={hovered.target}
            anchor={hovered.anchor}
            variant="section"
            onHoverChange={hovered.updatePreview}
            onActivate={(source, anchor) => {
              const existing = interaction.comments.find((comment) =>
                comment.page === pathname
                && comment.anchor.kind === "section"
                && comment.anchor.quote === anchor.quote
                && comment.anchor.locator === anchor.locator
              );
              if (existing) {
                editor.edit(existing, source);
                return;
              }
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
            type={editor.draft.type}
            sectionComments={activeSectionComments}
            activeCommentId={editor.draft.clientKey}
            saveState={editor.saveState}
            onBodyChange={editor.updateBody}
            onTypeChange={editor.updateType}
            onSelectSectionComment={(comment) => {
              void editor.saveCurrent().then((saved) => {
                if (!saved) return;
                const article = document.querySelector<HTMLElement>("[data-comment-content]");
                editor.edit(comment, editor.opener ?? findAnchor(comment.anchor, article ?? document) ?? document.body);
              });
            }}
            onAddSectionComment={(anchor, source) => {
              const article = document.querySelector<HTMLElement>("[data-comment-content]");
              const reference = findAnchor(anchor, article ?? document) ?? source;
              const range = document.createRange();
              range.selectNodeContents(reference);
              void editor.create(anchor, source, range);
            }}
            onCancel={() => void editor.discard({ restoreFocus: true })}
            onDismiss={() => void editor.close({ restoreFocus: true })}
          />
        )}
      </AnimatePresence>

      <AnimatePresence>
        {panel.isOpen && (
          <CommentsPanel
            comments={interaction.comments}
            pathname={pathname}
            loadError={interaction.error?.message ?? null}
            onClose={panel.close}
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
