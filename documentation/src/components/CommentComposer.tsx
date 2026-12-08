"use client";

// Responsibility: Anchors and manages the open Markdown comment composer.

import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import {
  arrow,
  autoPlacement,
  autoUpdate,
  hide,
  offset,
  shift,
  size,
  useFloating,
  type VirtualElement,
} from "@floating-ui/react";
import { motion, useReducedMotion } from "motion/react";

const loadMarkdownEditor = () => import("./MarkdownCommentEditor");
const MarkdownCommentEditor = lazy(loadMarkdownEditor);

export default function CommentComposer({
  reference,
  opener,
  body,
  onBodyChange,
  onDismiss,
}: {
  reference: Element | VirtualElement;
  opener: HTMLElement | null;
  body: string;
  onBodyChange: (body: string) => void;
  onDismiss: () => void;
}) {
  const dismiss = useRef(onDismiss);
  dismiss.current = onDismiss;
  const openerRef = useRef(opener);
  openerRef.current = opener;
  const reduceMotion = useReducedMotion();
  const arrowRef = useRef<HTMLDivElement>(null);
  const composerRef = useRef<HTMLDivElement>(null);
  const [positionedReference, setPositionedReference] = useState<Element | VirtualElement | null>(null);
  const {
    refs: { setFloating, setPositionReference },
    floatingStyles,
    middlewareData,
    isPositioned,
    placement,
  } = useFloating({
    open: true,
    placement: "bottom-start",
    strategy: "fixed",
    transform: false,
    middleware: [
      offset(8),
      autoPlacement({
        padding: 8,
        allowedPlacements: ["top-start", "top-end", "bottom-start", "bottom-end", "left-start", "right-start"],
      }),
      shift({ padding: 8, crossAxis: true }),
      arrow({ element: arrowRef, padding: 8 }),
      size({
        padding: 8,
        apply({ availableWidth, availableHeight, elements }) {
          elements.floating.style.maxWidth = `${Math.max(0, availableWidth)}px`;
          elements.floating.style.maxHeight = `${Math.max(0, availableHeight)}px`;
        },
      }),
      hide({ strategy: "referenceHidden" }),
    ],
    whileElementsMounted: autoUpdate,
    onOpenChange: (nextOpen) => {
      if (!nextOpen) dismiss.current();
    },
  });
  const referenceReady = positionedReference === reference && isPositioned;
  const rows = Math.max(1, body.split("\n").reduce(
    (total, line) => total + Math.max(1, Math.ceil(line.length / 36)),
    0,
  ));
  const editorHeight = Math.min(180, 28 + rows * 24);
  const transformOrigin = placement.startsWith("left")
    ? "right center"
    : placement.startsWith("right")
      ? "left center"
      : placement.startsWith("top")
        ? "center bottom"
        : "center top";

  useLayoutEffect(() => {
    setPositionReference(reference);
    setPositionedReference(reference);
  }, [reference, setPositionReference]);

  useEffect(() => {
    void loadMarkdownEditor();
  }, []);

  const setComposerElement = useCallback((element: HTMLDivElement | null) => {
    composerRef.current = element;
    setFloating(element);
  }, [setFloating]);

  useEffect(() => {
    const handleOutsidePointerDown = (event: PointerEvent) => {
      if (!(event.target instanceof Node)) return;
      if (composerRef.current?.contains(event.target) || openerRef.current?.contains(event.target)) return;
      dismiss.current();
    };
    document.addEventListener("pointerdown", handleOutsidePointerDown, true);
    return () => document.removeEventListener("pointerdown", handleOutsidePointerDown, true);
  }, []);

  useEffect(() => {
    if (referenceReady && middlewareData.hide?.referenceHidden) dismiss.current();
  }, [middlewareData.hide?.referenceHidden, referenceReady]);

  return (
    <div className="pointer-events-none fixed inset-0 z-[80]" data-comment-composer>
      <motion.div
        ref={setComposerElement}
        transition={{ duration: reduceMotion ? 0.12 : 0.16, ease: [0.23, 1, 0.32, 1] }}
        initial={{ opacity: 0, scale: 0.97 }}
        animate={referenceReady
          ? { opacity: 1, scale: 1 }
          : { opacity: 0, scale: 0.97 }}
        exit={{ opacity: 0, scale: 0.98 }}
        className="pointer-events-auto relative inline-block overflow-visible rounded-2xl border border-border bg-card text-foreground shadow-xl"
        data-comment-toolbar
        style={{
          ...floatingStyles,
          zIndex: 80,
          visibility: referenceReady ? "visible" : "hidden",
          transformOrigin,
        }}
      >
        <div
          ref={arrowRef}
          aria-hidden="true"
          className={`pointer-events-none absolute z-20 size-3 bg-card ${
            placement.startsWith("right")
              ? "left-[-6px] [clip-path:polygon(0_50%,100%_0,100%_100%)]"
              : placement.startsWith("left")
                ? "right-[-6px] [clip-path:polygon(0_0,100%_50%,0_100%)]"
                : placement.startsWith("top")
                  ? "bottom-[-6px] [clip-path:polygon(0_0,100%_0,50%_100%)]"
                  : "top-[-6px] [clip-path:polygon(0_100%,100%_100%,50%_0)]"
          }`}
          style={{
            left: middlewareData.arrow?.x,
            top: middlewareData.arrow?.y,
            filter: "drop-shadow(0 0 1px var(--border))",
          }}
        />
        <div
          className="relative flex min-h-0 w-[280px] min-w-[260px] max-h-full max-w-full resize flex-col overflow-auto rounded-2xl bg-card"
          style={{ height: editorHeight + 16 }}
        >
          <div className="min-h-0 min-w-0 flex-1 px-0.5 pb-0.5 pt-0.5">
            <Suspense fallback={<div className="h-full min-h-20 w-full" />}>
              <MarkdownCommentEditor value={body} onChange={onBodyChange} />
            </Suspense>
          </div>
        </div>
      </motion.div>
    </div>
  );
}
