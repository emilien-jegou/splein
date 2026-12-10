"use client";

// Responsibility: Displays comments in a translucent drawer with swipe-to-delete actions.

import { useEffect, useMemo, useRef, type CSSProperties } from "react";
import { AnimatePresence, motion, useIsPresent, useReducedMotion } from "motion/react";
import { findAnchor, type DocComment } from "@/lib/comment-store";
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
  onEdit,
  onDelete,
  onGoTo,
}: {
  comments: DocComment[];
  pathname: string;
  loadError: boolean;
  onEdit: (comment: DocComment, focus: HTMLElement) => void;
  onDelete: (id: string) => Promise<void>;
  onGoTo: (comment: DocComment) => void;
}) {
  const reduceMotion = useReducedMotion();
  const isPresent = useIsPresent();
  const panelRef = useRef<HTMLElement>(null);
  const resolvedAnchors = useMemo(() => {
    const root = document.querySelector("[data-comment-content]") ?? document;
    return new Map(
      comments
        .filter((comment) => comment.page === pathname)
        .map((comment) => [comment.id, findAnchor(comment.anchor, root)]),
    );
  }, [comments, pathname]);

  useEffect(() => {
    if (isPresent) panelRef.current?.querySelector<HTMLElement>("[data-comment-card]")?.focus();
  }, [isPresent]);

  return (
    <>
      <motion.div
        className="pointer-events-none fixed inset-y-0 right-0 z-[69] w-full max-w-[440px]"
        initial={{ opacity: 0 }}
        animate={{ opacity: 1 }}
        exit={{ opacity: 0 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.2 }}
        style={backdropStyle}
        aria-hidden="true"
      />
      <motion.aside
        ref={panelRef}
        aria-label="Documentation comments"
        className="fixed inset-y-0 right-0 z-[70] flex w-full max-w-[440px] flex-col overflow-hidden bg-transparent"
        initial={{ x: reduceMotion ? 0 : 24 }}
        animate={{ x: 0 }}
        exit={{ x: reduceMotion ? 0 : 24 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.24, ease: [0.16, 1, 0.3, 1] }}
      >
        {loadError && (
          <p role="alert" className="m-4 text-sm text-destructive">
            Comments could not be loaded or changed.
          </p>
        )}
        <div className="min-h-0 flex-1 space-y-3 overflow-y-auto overscroll-contain p-4">
          {comments.length === 0 && !loadError && (
            <p className="rounded-xl border border-[#28282A] bg-[#131314] p-4 text-sm text-[#878684]">
              No comments yet. Select text or hover a section to leave one.
            </p>
          )}
          <AnimatePresence initial={false}>
            {comments.map((comment) => {
              const isCurrent = comment.page === pathname;
              const located = isCurrent && !!resolvedAnchors.get(comment.id);
              return (
                <CommentCard
                  key={comment.id}
                  comment={comment}
                  located={located}
                  isCurrent={isCurrent}
                  onEdit={onEdit}
                  onDelete={onDelete}
                  onGoTo={onGoTo}
                />
              );
            })}
          </AnimatePresence>
        </div>
      </motion.aside>
    </>
  );
}
