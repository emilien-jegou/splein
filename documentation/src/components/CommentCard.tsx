"use client";

// Responsibility: Renders one navigable, editable, swipe-deletable comment.

import { useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { motion, useReducedMotion } from "motion/react";
import { shouldDeleteComment } from "@/lib/comment-gesture";
import type { DocComment } from "@/lib/comment-store";
import CommentMarkdown from "./comment-markdown";

export default function CommentCard({
  comment,
  located,
  isCurrent,
  onEdit,
  onDelete,
  onGoTo,
}: {
  comment: DocComment;
  located: boolean;
  isCurrent: boolean;
  onEdit: (comment: DocComment, focus: HTMLElement) => void;
  onDelete: (id: string) => Promise<void>;
  onGoTo: (comment: DocComment) => void;
}) {
  const [deleteArmed, setDeleteArmed] = useState(false);
  const reduceMotion = useReducedMotion();
  const suppressClick = useRef(false);

  const navigateFromCard = (event: MouseEvent<HTMLElement>) => {
    if (event.target instanceof Element && event.target.closest("a, button")) return;
    onGoTo(comment);
  };

  const handleKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    if (event.target !== event.currentTarget) return;
    if (event.key === "Delete") {
      event.preventDefault();
      void onDelete(comment.id).catch(() => undefined);
    } else if (event.key === "Enter") {
      event.preventDefault();
      onGoTo(comment);
    }
  };

  const commitSwipe = (distance: number, velocity: number) => {
    if (!shouldDeleteComment({ horizontalDistance: distance, horizontalVelocity: velocity })) {
      setDeleteArmed(false);
      return;
    }
    void onDelete(comment.id).catch(() => setDeleteArmed(false));
  };

  return (
    <motion.article
      data-comment-card
      tabIndex={0}
      aria-keyshortcuts="Delete Enter"
      aria-describedby={`comment-delete-hint-${comment.id}`}
      onKeyDown={handleKeyDown}
      onPointerDownCapture={() => {
        suppressClick.current = false;
      }}
      onClickCapture={(event) => {
        if (!suppressClick.current) return;
        suppressClick.current = false;
        event.preventDefault();
        event.stopPropagation();
      }}
      onClick={navigateFromCard}
      onDoubleClick={(event) => onEdit(comment, event.currentTarget)}
      drag="x"
      dragDirectionLock
      dragConstraints={{ left: 0, right: 128 }}
      dragElastic={{ left: 0, right: 0.16 }}
      dragMomentum={false}
      onDragStart={() => {
        suppressClick.current = true;
        setDeleteArmed(false);
      }}
      onDrag={(_, info) => setDeleteArmed(info.offset.x >= 40)}
      onDragEnd={(_, info) => commitSwipe(info.offset.x, info.velocity.x)}
      initial={{ opacity: 0, x: reduceMotion ? 0 : 12 }}
      animate={{ opacity: 1, x: 0 }}
      exit={{ opacity: 0, x: reduceMotion ? 0 : 100 }}
      transition={{ duration: reduceMotion ? 0.12 : 0.18 }}
      className={`relative touch-pan-y cursor-pointer overflow-hidden rounded-xl border p-3 outline-none focus-visible:ring-2 focus-visible:ring-ring ${
        deleteArmed
          ? "border-destructive/50 bg-destructive/10 text-destructive"
          : "border-border bg-card/35"
      }`}
    >
      <span id={`comment-delete-hint-${comment.id}`} className="sr-only">
        Click to go to the passage, double-click to edit, swipe right to delete, or press Delete.
      </span>
      <motion.div
        aria-hidden="true"
        initial={false}
        animate={{ opacity: deleteArmed ? 1 : 0, scale: deleteArmed ? 1 : 0.98 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.2, ease: "easeOut" }}
        className="pointer-events-none absolute inset-0 z-10 grid place-items-center font-semibold text-destructive"
      >
        Delete
      </motion.div>
      <motion.div
        animate={{ opacity: deleteArmed ? 0 : 1 }}
        transition={{ duration: reduceMotion ? 0.12 : 0.2, ease: "easeOut" }}
        className="relative"
      >
        {comment.anchor.quote && (
          <p className="mb-2 line-clamp-2 text-xs text-muted-foreground">
            “{comment.anchor.quote}”{isCurrent && !located ? " · location unavailable" : ""}
          </p>
        )}
        {comment.body
          ? <CommentMarkdown value={comment.body} />
          : <p className="text-sm text-muted-foreground">Draft comment</p>}
      </motion.div>
    </motion.article>
  );
}
