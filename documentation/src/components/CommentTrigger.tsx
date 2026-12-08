"use client";

// Responsibility: Presents an anchored comment trigger and reports its hover state.

import { useLayoutEffect, useState } from "react";
import {
  autoUpdate,
  autoPlacement,
  flip,
  offset,
  shift,
  useFloating,
  type VirtualElement,
} from "@floating-ui/react";
import { Message01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { motion } from "motion/react";
import type { CommentAnchor } from "@/lib/comment-store";

export default function CommentTrigger({
  reference,
  anchor,
  onActivate,
  onHoverChange,
  variant,
}: {
  reference: Element | VirtualElement;
  anchor: CommentAnchor;
  onActivate: (source: HTMLButtonElement, anchor: CommentAnchor) => void;
  onHoverChange?: (hovering: boolean) => void;
  variant: "selection" | "section";
}) {
  const [activeReference, setActiveReference] = useState<Element | VirtualElement | null>(null);
  const {
    refs: { setFloating, setPositionReference },
    floatingStyles,
    isPositioned,
  } = useFloating({
    open: true,
    placement: variant === "selection" ? "bottom" : "left-start",
    strategy: "fixed",
    middleware: [
      offset(8),
      ...(variant === "selection"
        ? [autoPlacement({
          padding: 8,
          allowedPlacements: ["top-start", "top-end", "bottom-start", "bottom-end", "left-start", "right-start"],
        })]
        : [flip({ padding: 8 })]),
      shift({ padding: 8, crossAxis: true }),
    ],
    whileElementsMounted: autoUpdate,
  });

  useLayoutEffect(() => {
    setPositionReference(reference);
    setActiveReference(reference);
  }, [reference, setPositionReference]);

  return (
    <motion.div
      ref={setFloating}
      data-comment-composer
      data-comment-toolbar
      initial={{ opacity: 0 }}
      animate={{ opacity: 1 }}
      exit={{ opacity: 0 }}
      transition={{ duration: 0.1, ease: "easeOut" }}
      style={{
        ...floatingStyles,
        zIndex: 80,
        visibility: activeReference === reference && isPositioned ? "visible" : "hidden",
      }}
        className="pointer-events-auto fixed"
      onPointerEnter={() => onHoverChange?.(true)}
      onPointerLeave={() => onHoverChange?.(false)}
    >
      <button
        type="button"
        aria-label="Add a comment"
        className={`grid place-items-center text-fg-muted opacity-100 transition-colors hover:text-fg-body hover:opacity-100 focus-visible:opacity-100 ${
          variant === "selection"
            ? "size-8 rounded-full border border-border bg-card shadow-sm"
            : "size-6 rounded-md"
        }`}
        onClick={(event) => onActivate(event.currentTarget, anchor)}
      >
        <HugeiconsIcon icon={Message01Icon} size={16} strokeWidth={1.7} aria-hidden="true" />
      </button>
    </motion.div>
  );
}
