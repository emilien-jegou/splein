"use client";

// Responsibility: Displays a persistent comment marker beside a section anchor.

import { useEffect, useLayoutEffect, useMemo, useState } from "react";
import {
  autoUpdate,
  flip,
  offset,
  useFloating,
} from "@floating-ui/react";
import { Message01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { motion, useReducedMotion } from "motion/react";
import type { DocComment } from "@/lib/comment-store";
import { findAnchor } from "@/lib/comment-store";
import { COMMENT_TYPE_PRESENTATION } from "@/lib/comment-type";

export default function CommentSectionMarker({
  comments,
  onEdit,
}: {
  comments: DocComment[];
  onEdit: (comment: DocComment, source: HTMLElement) => void;
}) {
  const [activeReference, setActiveReference] = useState<HTMLElement | null>(null);
  const [inView, setInView] = useState(false);
  const reduceMotion = useReducedMotion();
  const comment = comments[0];
  const root = document.querySelector("[data-comment-content]") ?? document;
  const reference = useMemo(() => findAnchor(comment.anchor, root), [comment.anchor, root]);
  const isExternalSection = !reference?.closest("table");
  const {
    refs: { setFloating, setPositionReference },
    floatingStyles,
    isPositioned,
  } = useFloating({
    open: !!reference && isExternalSection,
    placement: "left-start",
    strategy: "fixed",
    transform: false,
    middleware: [offset(8), flip({ padding: 8 })],
    whileElementsMounted: autoUpdate,
  });
  const referenceReady = activeReference === reference && isPositioned;

  useLayoutEffect(() => {
    if (!reference) return;
    setPositionReference(reference);
    setActiveReference(reference);
  }, [reference, setPositionReference]);

  useEffect(() => {
    if (!reference) return;
    const scrollRoot = reference.closest<HTMLElement>("[data-scroll-root]");
    const observer = new IntersectionObserver(
      ([entry]) => setInView(entry.isIntersecting),
      { root: scrollRoot ?? null },
    );
    observer.observe(reference);
    return () => observer.disconnect();
  }, [reference]);

  if (!reference || !isExternalSection) return null;
  const visible = referenceReady && inView;

  return (
    <motion.div
      ref={setFloating}
      data-comment-toolbar
      data-comment-section-marker
      className="fixed flex items-center gap-1"
      initial={{ opacity: 0, scale: reduceMotion ? 0.96 : 0.78 }}
       animate={visible
        ? { opacity: 1, scale: 1 }
        : { opacity: 0, scale: reduceMotion ? 0.96 : 0.78 }}
      transition={{
        duration: reduceMotion ? 0.12 : 0.24,
        ease: [0.23, 1, 0.32, 1],
      }}
      style={{
        ...floatingStyles,
        zIndex: 60,
        visibility: visible ? "visible" : "hidden",
        pointerEvents: visible ? "auto" : "none",
        transformOrigin: "right center",
      }}
      aria-hidden={!visible}
    >
      <button
        type="button"
        aria-label={`Open ${comments.length} section comment${comments.length === 1 ? "" : "s"}: ${comment.anchor.quote}`}
        className={`relative grid size-9 place-items-center rounded-full border shadow-sm transition-colors ${COMMENT_TYPE_PRESENTATION[comment.type].marker}`}
        tabIndex={0}
        onClick={(event) => onEdit(comments[0], event.currentTarget)}
      >
        <HugeiconsIcon icon={Message01Icon} size={15} strokeWidth={1.7} aria-hidden="true" />
        {comments.length > 1 && (
          <span className="absolute -right-1.5 -top-1.5 grid min-h-4 min-w-4 place-items-center rounded-full bg-foreground px-1 text-[10px] leading-none text-background">
            {comments.length}
          </span>
        )}
      </button>
    </motion.div>
  );
}
