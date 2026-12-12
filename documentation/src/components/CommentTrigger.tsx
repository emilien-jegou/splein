"use client";

// Responsibility: Presents an anchored comment trigger and reports its hover state.

import { useLayoutEffect, useState } from "react";
import {
  autoUpdate,
  flip,
  offset,
  shift,
  useFloating,
  type VirtualElement,
} from "@floating-ui/react";
import { Message01Icon } from "@hugeicons/core-free-icons";
import { HugeiconsIcon } from "@hugeicons/react";
import { motion, useReducedMotion } from "motion/react";
import type { CommentAnchor } from "@/lib/comment-store";
import { useSectionCommentVisibility } from "../hooks/useSectionCommentVisibility";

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
  const [focused, setFocused] = useState(false);
  const nearStart = useSectionCommentVisibility(
    variant === "section" && reference instanceof Element ? reference : null,
    variant === "section",
  );
  const visible = variant === "selection" || nearStart || focused;
  const isSelection = variant === "selection";
  const reduceMotion = useReducedMotion();
  const hiddenScale = isSelection ? 0.72 : 0.78;
  const {
    refs: { setFloating, setPositionReference },
    floatingStyles,
    isPositioned,
  } = useFloating({
    open: true,
    placement: variant === "selection" ? "top-start" : "left-start",
    strategy: "fixed",
    transform: false,
    middleware: [
      offset(8),
      ...(variant === "selection"
        ? [flip({ padding: 8, fallbackPlacements: ["bottom-start", "top-end", "bottom-end"] })]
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
      initial={reduceMotion ? false : { opacity: 0, scale: hiddenScale, y: isSelection ? 6 : 0 }}
      animate={{
        opacity: visible ? 1 : 0,
        scale: visible ? 1 : hiddenScale,
        y: visible ? 0 : isSelection ? 6 : 0,
      }}
      exit={reduceMotion
        ? { opacity: 0 }
        : { opacity: 0, scale: hiddenScale, y: isSelection ? 4 : 0 }}
      transition={
        isSelection && !reduceMotion
          ? { type: "spring", stiffness: 480, damping: 22, mass: 0.75 }
          : { duration: isSelection ? 0.1 : 0.14, ease: "easeOut" }
      }
      style={{
        ...floatingStyles,
        zIndex: 80,
        visibility: activeReference === reference && isPositioned ? "visible" : "hidden",
        pointerEvents: visible ? "auto" : "none",
      }}
      aria-hidden={variant === "section" && !visible}
      className="fixed"
      onPointerEnter={() => onHoverChange?.(true)}
      onPointerLeave={() => onHoverChange?.(false)}
      onFocusCapture={() => setFocused(true)}
      onBlurCapture={(event) => {
        if (!event.currentTarget.contains(event.relatedTarget as Node | null)) {
          setFocused(false);
        }
      }}
    >
      <button
        type="button"
        aria-label="Add a comment"
        className={`place-items-center text-fg-muted opacity-100 transition-colors hover:text-fg-body hover:opacity-100 focus-visible:opacity-100 ${
          variant === "selection"
            ? "size-8 rounded-full border border-border bg-card shadow-sm"
            : "grid size-9 rounded-lg"
          }`}
        tabIndex={visible ? 0 : -1}
        onClick={(event) => onActivate(event.currentTarget, anchor)}
      >
        <HugeiconsIcon icon={Message01Icon} size={16} strokeWidth={1.7} aria-hidden="true" />
      </button>
    </motion.div>
  );
}
