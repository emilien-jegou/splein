// Responsibility: Owns comment draft state, autosave, and editor dismissal.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { findAnchor, type DocComment, type CommentAnchor } from "@/lib/comment-store";
import { createCommentWriter, editorDraft, type CommentEditorDraft } from "@/lib/comment-editor";
import type { VirtualElement } from "@floating-ui/react";
import type { useComments } from "../components/CommentProvider";

type CommentCommands = ReturnType<typeof useComments>;
type ComposerReference = HTMLElement | VirtualElement;

export type CommentSaveState = "idle" | "saving" | "saved" | "error";

function titleFor(pathname: string) {
  const heading = document.querySelector<HTMLElement>("[data-comment-content] h1");
  return heading?.textContent?.trim() || pathname.split("/").filter(Boolean).at(-1) || "Documentation";
}

export function useCommentEditor(pathname: string, commands: CommentCommands) {
  const [draft, setDraft] = useState<CommentEditorDraft | null>(null);
  const [opener, setOpener] = useState<HTMLElement | null>(null);
  const [reference, setReference] = useState<ComposerReference | null>(null);
  const [saveState, setSaveState] = useState<CommentSaveState>("idle");
  const activeDraft = useRef<CommentEditorDraft | null>(draft);
  const editorFocusTarget = useRef<HTMLElement | null>(null);
  const original = useRef<DocComment | null>(null);
  const lastSaved = useRef("");
  activeDraft.current = draft;
  const writer = useMemo(() => createCommentWriter(commands.save), [commands.save]);

  const edit = useCallback((comment: DocComment, source: HTMLElement) => {
    const next = editorDraft(comment);
    const article = document.querySelector<HTMLElement>("[data-comment-content]");
    const anchor = findAnchor(comment.anchor, article ?? document)
      ?? (article?.contains(source)
        ? source.closest<HTMLElement>(
          "[data-comment-text], p, li, blockquote, h1, h2, h3, h4, h5, h6, pre, td, th",
        ) ?? source
        : source);
    editorFocusTarget.current = anchor;
    original.current = comment;
    setOpener(source);
    setReference(anchor);
    setSaveState("saved");
    lastSaved.current = `${next.clientKey}:${next.body}`;
    activeDraft.current = next;
    setDraft(next);
  }, []);

  const create = useCallback((anchor: CommentAnchor, source: HTMLElement, range: Range) => {
    if (activeDraft.current) return;
    const article = document.querySelector<HTMLElement>("[data-comment-content]");
    const anchorElement = findAnchor(anchor, article ?? document);
    editorFocusTarget.current = anchorElement;
    const initialRect = range.getBoundingClientRect();
    const clientKey = crypto.randomUUID();
    const next: CommentEditorDraft = {
      id: clientKey,
      page: pathname,
      title: titleFor(pathname),
      body: "",
      anchor,
      clientKey,
      isNew: true,
    };
    setOpener(source);
    setReference({
      getBoundingClientRect: () => {
        const rangeRect = range.getBoundingClientRect();
        return rangeRect.width > 0 && rangeRect.height > 0
          ? rangeRect
          : anchorElement?.getBoundingClientRect() ?? initialRect;
      },
      contextElement: anchorElement ?? article ?? undefined,
    });
    original.current = null;
    setSaveState("idle");
    activeDraft.current = next;
    setDraft(next);
  }, [pathname]);

  const updateBody = useCallback((body: string) => {
    setDraft((current) => current && { ...current, body });
  }, []);

  useEffect(() => {
    if (!draft || !draft.body.trim()) return;
    const snapshot = `${draft.clientKey}:${draft.body}`;
    if (lastSaved.current === snapshot) return;
    setSaveState("saving");
    const timer = window.setTimeout(async () => {
      try {
        const saved = await writer.save(draft);
        if (
          activeDraft.current?.clientKey !== draft.clientKey
          || activeDraft.current.body !== draft.body
        ) return;
        lastSaved.current = snapshot;
        setSaveState("saved");
        setDraft({ ...saved, clientKey: draft.clientKey, isNew: false });
      } catch {
        setSaveState("error");
      }
    }, 350);
    return () => window.clearTimeout(timer);
  }, [draft, writer]);

  const focusOpener = useCallback(() => {
    window.setTimeout(() => {
      const target = opener?.isConnected ? opener : editorFocusTarget.current;
      if (!target?.isConnected) return;
      const needsTabIndex = !target.hasAttribute("tabindex");
      if (needsTabIndex) target.setAttribute("tabindex", "-1");
      target.focus();
      if (needsTabIndex) {
        target.addEventListener("blur", () => target.removeAttribute("tabindex"), { once: true });
      }
    }, 0);
  }, [opener]);

  const clearDraft = useCallback(() => {
    activeDraft.current = null;
    original.current = null;
    setDraft(null);
    setReference(null);
    setSaveState("idle");
  }, []);

  const close = useCallback(async ({ restoreFocus = false }: { restoreFocus?: boolean } = {}) => {
    if (!draft) return;
    try {
      if (draft.body.trim()) await writer.save(draft);
      else await writer.remove(draft, commands.remove);
    } catch {
      return;
    }
    clearDraft();
    if (restoreFocus) focusOpener();
  }, [clearDraft, commands.remove, draft, focusOpener, writer]);

  // Cancel restores an edited comment and deletes a draft that was never
  // meant to exist, undoing whatever autosave already committed.
  const discard = useCallback(async ({ restoreFocus = false }: { restoreFocus?: boolean } = {}) => {
    if (!draft) return;
    try {
      const saved = original.current;
      if (saved) {
        if (draft.body !== saved.body) {
          await writer.save({ ...saved, clientKey: saved.id, isNew: false });
        }
      } else {
        await writer.remove(draft, commands.remove);
      }
    } catch {
      return;
    }
    clearDraft();
    if (restoreFocus) focusOpener();
  }, [clearDraft, commands.remove, draft, focusOpener, writer]);

  const removeById = useCallback(async (id: string) => {
    if (draft?.id === id) {
      await writer.remove(draft, commands.remove);
      clearDraft();
      return;
    }
    await commands.remove(id);
  }, [clearDraft, commands.remove, draft, writer]);

  return {
    draft,
    opener,
    reference,
    saveState,
    rememberOpener: setOpener,
    edit,
    create,
    updateBody,
    close,
    discard,
    removeById,
  };
}
