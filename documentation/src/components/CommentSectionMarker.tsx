"use client";

// Responsibility: Displays a persistent comment marker beside a section anchor.

import { useLayoutEffect, useMemo, useState } from "react";
import {
  autoUpdate,
  flip,
  offset,
  shift,
  useFloating,
} from "@floating-ui/react";
import { Message01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { motion, useReducedMotion } from "motion/react";
import type { DocComment } from "@/lib/comment-store";
import { findAnchor } from "@/lib/comment-store";

export default function CommentSectionMarker({
  comment,
  onEdit,
}: {
  comment: DocComment;
  onEdit: (comment: DocComment, source: HTMLElement) => void;
}) {
  const [activeReference, setActiveReference] = useState<HTMLElement | null>(null);
  const reduceMotion = useReducedMotion();
  const root = document.querySelector("[data-comment-content]") ?? document;
  const reference = useMemo(() => findAnchor(comment.anchor, root), [comment.anchor, root]);
  const isExternalSection = !reference?.closest("table");
  const referenceReady = activeReference === reference && isPositioned;
  const {
    refs: { setFloating, setPositionReference },
    floatingStyles,
    isPositioned,
  } = useFloating({
    open: !!reference && isExternalSection,
    placement: "left-start",
    strategy: "fixed",
    middleware: [offset(8), flip({ padding: 8 }), shift({ padding: 8 })],
    whileElementsMounted: autoUpdate,
  });

  useLayoutEffect(() => {
    if (!reference) return;
    setPositionReference(reference);
    setActiveReference(reference);
  }, [reference, setPositionReference]);

  if (!reference || !isExternalSection) return null;

  return (
    <motion.div
      ref={setFloating}
      data-comment-toolbar
      className="pointer-events-auto fixed"
      initial={{ opacity: 0, scale: reduceMotion ? 0.99 : 0.97 }}
      animate={referenceReady
        ? { opacity: 1, scale: 1 }
        : { opacity: 0, scale: reduceMotion ? 0.99 : 0.97 }}
      transition={{
        duration: reduceMotion ? 0.12 : 0.14,
        ease: [0.23, 1, 0.32, 1],
      }}
      style={{
        ...floatingStyles,
        zIndex: 60,
        visibility: referenceReady ? "visible" : "hidden",
        transformOrigin: "right center",
      }}
    >
      <button
        type="button"
        aria-label={`Edit section comment: ${comment.anchor.quote}`}
        className="grid size-6 place-items-center rounded-full border border-blue-400/20 bg-blue-400/10 text-blue-300 shadow-sm transition-colors hover:bg-blue-400/20"
        onClick={(event) => onEdit(comment, event.currentTarget)}
      >
        <HugeiconsIcon icon={Message01Icon} size={15} strokeWidth={1.7} aria-hidden="true" />
      </button>
    </motion.div>
  );
}
