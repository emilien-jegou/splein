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
  saveState,
  onBodyChange,
  onCancel,
  onDismiss,
}: {
  reference: Element | VirtualElement;
  opener: HTMLElement | null;
  body: string;
  saveState: "idle" | "saving" | "saved" | "error";
  onBodyChange: (body: string) => void;
  onCancel: () => void;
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
    (total, line) => total + Math.max(1, Math.ceil(line.length / 30)),
    0,
  ));
  const editorHeight = Math.min(160, rows * 18);
  const status = saveState === "error"
    ? { label: "Not saved", color: "#FF7369" }
    : saveState === "saving"
      ? { label: "Saving…", color: "#9C9DA1" }
      : { label: "Auto-saved", color: "#2A9C40" };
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
    <motion.div
      ref={setComposerElement}
      transition={{ duration: reduceMotion ? 0.12 : 0.16, ease: [0.23, 1, 0.32, 1] }}
      initial={{ opacity: 0, scale: 0.97 }}
      animate={referenceReady
        ? { opacity: 1, scale: 1 }
        : { opacity: 0, scale: 0.97 }}
      exit={{ opacity: 0, scale: 0.98 }}
      className="pointer-events-auto fixed inline-block overflow-visible rounded-2xl border border-border bg-card text-foreground shadow-xl"
      data-comment-toolbar
      data-comment-composer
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
      <div className="relative flex min-h-[88px] w-[320px] min-w-0 max-h-full max-w-full flex-col gap-1.5 overflow-hidden rounded-2xl bg-card p-1.5 text-xs/4 [font-synthesis:none] wrap-anywhere antialiased">
        <div className="flex items-start gap-1 p-1">
          <span className="inline-flex shrink-0 items-center gap-[3.75px] rounded-[7px] border border-solid border-[#FB795303] bg-[#FB795312] py-px pl-[4.5px] pr-1.5 text-[12px] leading-[140%] text-[#FE6D42]">
            Issue
          </span>
          <div className="min-w-0 flex-1" style={{ height: editorHeight }}>
            <Suspense fallback={<div className="h-full w-full" />}>
              <MarkdownCommentEditor value={body} onChange={onBodyChange} />
            </Suspense>
          </div>
        </div>
        <div className="mt-auto flex items-end justify-between gap-2">
          <div
            role="status"
            aria-live="polite"
            className="flex items-center gap-px p-0.75 text-[10px] leading-[120%]"
            style={{ color: status.color }}
          >
            <svg xmlns="http://www.w3.org/2000/svg" width="10" height="10" viewBox="0 0 7.5 7.5" aria-hidden="true" className="shrink-0">
              <path d="M1.568 4.574l0.808 0.843C2.584 5.634 2.688 5.743 2.818 5.743s0.234-0.109 0.441-0.326L5.943 2.618" fill="none" stroke="currentColor" strokeWidth="0.8" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
            <span className="inline-block w-max shrink-0">{status.label}</span>
          </div>
          <div className="flex items-start gap-2 p-1.5">
            <button
              type="button"
              onClick={onCancel}
              className="grid items-center justify-items-center rounded-[9px] bg-[#1C1C1D] px-2.5 py-1 text-[14px] leading-[150%] font-medium tracking-[-0.165px] text-[#9C9DA1] hover:text-[#EBEAE6] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#DBDBDB]"
              style={{ boxShadow: "#FFFFFF14 0px 0px 0px 1px, #0000001F 0px 1px 1px, #0000000F 0px 4px 4px -1px" }}
            >
              Cancel
            </button>
            <button
              type="button"
              onClick={onDismiss}
              className="grid items-center justify-items-center rounded-[9px] bg-[#DBDBDB] px-2.5 py-1 text-[14px] leading-[150%] font-medium tracking-[-0.165px] text-[#1B1B1B] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-[#DBDBDB]"
              style={{ boxShadow: "#0000001F 0px 1px 1px, #0000000F 0px 4px 4px -1px" }}
            >
              Close
            </button>
          </div>
        </div>
      </div>
    </motion.div>
  );
}
