"use client";

// Responsibility: Renders one navigable, editable, swipe-deletable comment.

import { useRef, useState, type KeyboardEvent, type MouseEvent } from "react";
import { motion, useReducedMotion } from "motion/react";
import { shouldDeleteComment } from "@/lib/comment-gesture";
import type { DocComment } from "@/lib/comment-store";
import { COMMENT_TYPE_PRESENTATION } from "@/lib/comment-type";
import CommentMarkdown from "./comment-markdown";

export default function CommentCard({
  comment,
  located,
  isCurrent,
  sectionTitle,
  onEdit,
  onDelete,
  onGoTo,
}: {
  comment: DocComment;
  located: boolean;
  isCurrent: boolean;
  sectionTitle: string;
  onEdit: (comment: DocComment, focus: HTMLElement) => void;
  onDelete: (id: string) => Promise<void>;
  onGoTo: (comment: DocComment) => void;
}) {
  const [deleteArmed, setDeleteArmed] = useState(false);
  const [menuOpen, setMenuOpen] = useState(false);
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
  const elapsed = Math.max(0, Date.now() - comment.updatedAt);
  const timeAgo = elapsed < 60_000
    ? "just now"
    : elapsed < 3_600_000
      ? `${Math.floor(elapsed / 60_000)}m ago`
      : elapsed < 86_400_000
        ? `${Math.floor(elapsed / 3_600_000)}h ago`
        : `${Math.floor(elapsed / 86_400_000)}d ago`;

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
      className={`relative touch-pan-y cursor-pointer overflow-hidden rounded-[10px] border p-2 outline-none focus-visible:ring-2 focus-visible:ring-ring ${
        deleteArmed
          ? "border-destructive/50 bg-destructive/10 text-destructive"
          : "border-[#28282A] bg-[#13131459]"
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
        <div className="mb-1.5 flex items-start justify-between gap-2">
          <div className="min-w-0 flex-1">
            <div className="flex min-w-0 items-center gap-1">
              {COMMENT_TYPE_PRESENTATION[comment.type].label && (
                <span className={`shrink-0 rounded-[5px] px-1.5 py-0.5 text-[10px] leading-[142.857%] ${COMMENT_TYPE_PRESENTATION[comment.type].badge}`}>
                  {COMMENT_TYPE_PRESENTATION[comment.type].label}
                </span>
              )}
              <span className="min-w-0 truncate text-[11px] leading-[142.857%] font-medium text-white">
                {comment.title}{sectionTitle ? ` - ${sectionTitle}` : ""}
              </span>
            </div>
          </div>
          <button
            type="button"
            aria-label="Comment actions"
            aria-expanded={menuOpen}
            className="grid size-4 shrink-0 place-items-center text-[#ACACAC]"
            onClick={(event) => {
              event.stopPropagation();
              setMenuOpen((open) => !open);
            }}
          >
            <svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 12 12" aria-hidden="true">
              <path d="M6 6h0.25m3.251 0h0.249M2.501 6h0.249m3.25 0.501a0.501 0.501 90 1 0 0-1 0.501 0.501 90 0 0 0 1m3.501 0a0.501 0.501 90 1 0-0.001-1 0.501 0.501 90 0 0 0 1M2.501 6.501a0.501 0.501 90 1 0-0.001-1 0.501 0.501 90 0 0 0 1" fill="none" stroke="#ACACAC" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
          </button>
          {menuOpen && (
            <div className="absolute right-2 top-7 z-20 flex min-w-28 flex-col rounded-md border border-[#28282A] bg-[#131314] p-1 shadow-xl">
              <button type="button" className="rounded px-2 py-1 text-left text-xs text-[#EBEAE6] hover:bg-[#EBEAE60F]" onClick={(event) => { event.stopPropagation(); setMenuOpen(false); onEdit(comment, event.currentTarget); }}>Edit</button>
              <button type="button" className="rounded px-2 py-1 text-left text-xs text-[#EBEAE6] hover:bg-[#EBEAE60F]" onClick={(event) => { event.stopPropagation(); setMenuOpen(false); void onDelete(comment.id).catch(() => undefined); }}>Delete</button>
            </div>
          )}
        </div>
        <div className="flex flex-col gap-1">
          {comment.anchor.quote && (
            <div className="line-clamp-2 w-fit border-l border-[#7C7C7C] pl-2.5 text-[11px] leading-[120%] text-[#7C7C7C]">
              {comment.anchor.quote.split(/(\{…\})/g).map((part, index) =>
                part === "{…}"
                  ? <span key={index} className="text-[#FF7369]">{part}</span>
                  : <span key={index}>{part}</span>
              )}
              {isCurrent && !located ? " · location unavailable" : ""}
            </div>
          )}
          <div>
            {comment.body
              ? <CommentMarkdown value={comment.body} />
              : <span className="text-[#7B7B7B]">Draft comment</span>}
          </div>
          <div className="flex items-center justify-between gap-1 self-stretch pt-1">
            <button type="button" className="w-max shrink-0 text-[10px] leading-[120%] text-[#7B7B7B] hover:text-[#EBEAE6]" onClick={(event) => { event.stopPropagation(); onGoTo(comment); }}>
              Go to location
            </button>
            <span className="flex items-center gap-0.75 text-[10px] leading-[120%] text-[#7B7B7B]">
              <svg xmlns="http://www.w3.org/2000/svg" width="9" height="9" viewBox="0 0 6.75 6.75" aria-hidden="true">
                <path d="M3.958 1.093c0.21-0.227 0.314-0.34 0.426-0.407a0.872 0.872 90 0 1 0.873-0.014c0.113 0.063 0.221 0.174 0.437 0.394 0.216 0.22 0.324 0.331 0.385 0.448a0.925 0.925 90 0 1-0.012 0.891c-0.065 0.113-0.175 0.22-0.399 0.434l-2.644 2.548c-0.421 0.406-0.632 0.608-0.896 0.711s-0.553 0.095-1.131 0.08l-0.079-0.001c-0.176-0.004-0.265-0.006-0.315-0.065-0.051-0.058-0.044-0.148-0.031-0.328l0.008-0.097c0.04-0.505 0.059-0.758 0.158-0.985s0.269-0.411 0.609-0.78zM3.657 1.125l1.968 1.969M3.937 6.187h2.25" fill="none" stroke="#7B7B7B" strokeWidth="0.6" strokeLinecap="round" strokeLinejoin="round" />
              </svg>
              {timeAgo}
            </span>
          </div>
        </div>
      </motion.div>
    </motion.article>
  );
}
