"use client";

// Responsibility: Displays comments in a translucent drawer with swipe-to-delete actions.

import { useEffect, useMemo, useRef, type CSSProperties } from "react";
import { AnimatePresence, motion, useIsPresent, useReducedMotion } from "motion/react";
import { findAnchor, type DocComment } from "@/lib/comment-store";
import { ScrollArea } from "@/components/ui/scroll-area";
import CommentCard from "./CommentCard";

const backdropStyle: CSSProperties = {
  backdropFilter: "blur(10px) saturate(1.1)",
  WebkitBackdropFilter: "blur(10px) saturate(1.1)",
  maskImage: "linear-gradient(to left, black 0%, black 90%, transparent 100%)",
  WebkitMaskImage: "linear-gradient(to left, black 0%, black 90%, transparent 100%)",
};

export default function CommentsPanel({
  comments,
  pathname,
  loadError,
  onClose,
  onEdit,
  onDelete,
  onGoTo,
}: {
  comments: DocComment[];
  pathname: string;
  loadError: string | null;
  onClose: () => void;
  onEdit: (comment: DocComment, focus: HTMLElement) => void;
  onDelete: (id: string) => Promise<void>;
  onGoTo: (comment: DocComment) => void;
}) {
  const reduceMotion = useReducedMotion();
  const isPresent = useIsPresent();
  const panelRef = useRef<HTMLElement>(null);
  const commentContext = useMemo(() => {
    const root = document.querySelector("[data-comment-content]") ?? document;
    const headings = Array.from(root.querySelectorAll<HTMLElement>("h1,h2,h3,h4,h5,h6"));
    return new Map(comments.map((comment) => {
      const anchor = comment.page === pathname ? findAnchor(comment.anchor, root) : null;
      const heading = anchor
        ? headings.filter((candidate) =>
          candidate === anchor
          || !!(candidate.compareDocumentPosition(anchor) & Node.DOCUMENT_POSITION_FOLLOWING)
        ).at(-1)
        : undefined;
      return [comment.id, { located: anchor !== null, sectionTitle: heading?.textContent?.trim() ?? "" }] as const;
    }));
  }, [comments, pathname]);

  useEffect(() => {
    if (isPresent) panelRef.current?.querySelector<HTMLElement>("[data-comment-card]")?.focus();
  }, [isPresent]);

  // Menus (the top bar's copy menu) portal to the body, under a fixed
  // --z-popover. The drawer sits above that default, so lift the popups while
  // it is open rather than letting a menu open behind the glass.
  useEffect(() => {
    const root = document.documentElement;
    root.style.setProperty("--z-popover", "78");
    return () => {
      root.style.removeProperty("--z-popover");
    };
  }, []);

  return (
    <>
      <motion.div
        className="fixed inset-0 z-[69] cursor-default"
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.2 }}
        style={{ pointerEvents: isPresent ? "auto" : "none" }}
        aria-hidden="true"
        onClick={onClose}
      />
      <motion.aside
        ref={panelRef}
        aria-label="Documentation comments"
        className="pointer-events-none fixed inset-y-0 right-0 z-[70] flex w-full max-w-[440px] items-start justify-end pt-9"
        onClick={(event) => {
          if (event.target instanceof Element && event.target.closest("[data-comment-card]")) return;
          onClose();
        }}
        initial={{ x: reduceMotion ? 0 : 24 }}
        animate={{ x: 0, opacity: 1 }}
        exit={{ x: reduceMotion ? 0 : 24, opacity: 0 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.2, ease: [0.23, 1, 0.32, 1] }}
      >
        <div
          className={`relative w-[354px] max-w-full ${isPresent ? "pointer-events-auto" : "pointer-events-none"}`}
        >
          {/* The glass is sized to the list, not the viewport: an empty panel is
              a small card under the bar instead of a full-height strip, and the
              blur fades with the panel rather than snapping on behind it. */}
          <motion.div
            aria-hidden="true"
            className="pointer-events-none absolute inset-y-0 -left-[86px] right-0"
            style={backdropStyle}
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            transition={{ duration: reduceMotion ? 0.12 : 0.2, ease: [0.23, 1, 0.32, 1] }}
          />
          {loadError && (
            <div role="alert" className="relative z-10 m-0 p-4 pb-0 text-sm text-destructive">
              <p className="m-0">Comments could not be loaded or changed.</p>
              <p className="m-0 pt-1 text-xs text-fg-muted">{loadError}</p>
            </div>
          )}
          <ScrollArea
            className="relative z-10 min-h-0"
            viewportClassName="max-h-[calc(100dvh-2.25rem)] overscroll-contain scroll-fade [&>div[style]]:!block [&>div[style]]:!min-w-0"
          >
            <div className="flex flex-col gap-4 p-4">
              {comments.length === 0 && !loadError && (
                <p className="m-0 pt-2 text-center text-[11px] leading-[120%] text-[#7B7B7B]">
                  No comments yet
                </p>
              )}
              <AnimatePresence initial={false}>
                {comments.map((comment) => {
                  const isCurrent = comment.page === pathname;
                  const context = commentContext.get(comment.id);
                  return (
                    <CommentCard
                      key={comment.id}
                      comment={comment}
                      located={isCurrent && (context?.located ?? false)}
                      sectionTitle={isCurrent ? context?.sectionTitle ?? "" : ""}
                      isCurrent={isCurrent}
                      onEdit={onEdit}
                      onDelete={onDelete}
                      onGoTo={onGoTo}
                    />
                  );
                })}
              </AnimatePresence>
            </div>
          </ScrollArea>
        </div>
      </motion.aside>
    </>
  );
}
