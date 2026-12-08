// Responsibility: Owns comment draft state, autosave, and editor dismissal.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { findAnchor, type DocComment, type CommentAnchor } from "@/lib/comment-store";
import { createCommentWriter, editorDraft, type CommentEditorDraft } from "@/lib/comment-editor";
import type { VirtualElement } from "@floating-ui/react";
import type { useComments } from "../components/CommentProvider";

type CommentCommands = ReturnType<typeof useComments>;
type ComposerReference = HTMLElement | VirtualElement;

function titleFor(pathname: string) {
  const heading = document.querySelector<HTMLElement>("[data-comment-content] h1");
  return heading?.textContent?.trim() || pathname.split("/").filter(Boolean).at(-1) || "Documentation";
}

export function useCommentEditor(pathname: string, commands: CommentCommands) {
  const [draft, setDraft] = useState<CommentEditorDraft | null>(null);
  const [opener, setOpener] = useState<HTMLElement | null>(null);
  const [reference, setReference] = useState<ComposerReference | null>(null);
  const activeDraft = useRef<CommentEditorDraft | null>(draft);
  const editorFocusTarget = useRef<HTMLElement | null>(null);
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
    setOpener(source);
    setReference(anchor);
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
    const timer = window.setTimeout(async () => {
      try {
        const saved = await writer.save(draft);
        if (
          activeDraft.current?.clientKey !== draft.clientKey
          || activeDraft.current.body !== draft.body
        ) return;
        lastSaved.current = snapshot;
        setDraft({ ...saved, clientKey: draft.clientKey, isNew: false });
      } catch {}
    }, 350);
    return () => window.clearTimeout(timer);
  }, [draft, writer]);

  const close = useCallback(async ({ restoreFocus = false }: { restoreFocus?: boolean } = {}) => {
    if (!draft) return;
    try {
      if (draft.body.trim()) await writer.save(draft);
      else await writer.remove(draft, commands.remove);
    } catch {
      return;
    }
    activeDraft.current = null;
    setDraft(null);
    setReference(null);
    if (restoreFocus) {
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
    }
  }, [commands.remove, draft, opener, writer]);

  const removeById = useCallback(async (id: string) => {
    if (draft?.id === id) {
      await writer.remove(draft, commands.remove);
      setDraft(null);
      return;
    }
    await commands.remove(id);
  }, [commands.remove, draft, writer]);

  return {
    draft,
    opener,
    reference,
    rememberOpener: setOpener,
    edit,
    create,
    updateBody,
    close,
    removeById,
  };
}
