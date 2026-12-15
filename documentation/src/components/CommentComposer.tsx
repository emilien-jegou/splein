"use client";

// Responsibility: Anchors and manages the open Markdown comment composer.

import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties } from "react";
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
import {
  COMMENT_TYPE_PRESENTATION,
  COMMENT_TYPES,
  type CommentType,
} from "@/lib/comment-type";
import { DropdownMenu, DropdownTrigger, DropdownContent } from "@/components/ui/dropdown";
import { MenuItem } from "@/components/ui/menu-item";
import { Button } from "@/components/ui/button";
import { HugeiconsIcon } from "@hugeicons/react";
import { PlusIcon } from "@hugeicons/core-free-icons";
import { Tabs, TabsItem } from "@/components/ui/tabs";
import type { DocComment } from "@/lib/comment-store";

const loadMarkdownEditor = () => import("./MarkdownCommentEditor");
const MarkdownCommentEditor = lazy(loadMarkdownEditor);

function commentPreview(body: string, index: number) {
  const text = body
    .replace(/```[\s\S]*?```/g, " ")
    .replace(/`([^`]*)`/g, "$1")
    .replace(/!\[([^\]]*)\]\([^)]*\)|\[([^\]]+)\]\([^)]*\)/g, "$1$2")
    .replace(/[*_~>#]/g, "")
    .replace(/\s+/g, " ")
    .trim();
  return text ? text.slice(0, 40) : `Comment ${index + 1}`;
}

export default function CommentComposer({
  reference,
  opener,
  body,
  type,
  sectionComments,
  activeCommentId,
  saveState,
  onBodyChange,
  onTypeChange,
  onSelectSectionComment,
  onAddSectionComment,
  onCancel,
  onDismiss,
}: {
  reference: Element | VirtualElement;
  opener: HTMLElement | null;
  body: string;
  type: CommentType;
  sectionComments: DocComment[];
  activeCommentId: string;
  saveState: "idle" | "saving" | "saved" | "error";
  onBodyChange: (body: string) => void;
  onTypeChange: (type: CommentType) => void;
  onSelectSectionComment: (comment: DocComment) => void;
  onAddSectionComment: (anchor: DocComment["anchor"], source: HTMLElement) => void;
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
  const sectionTabRowRef = useRef<HTMLDivElement>(null);
  const [compactSectionTabs, setCompactSectionTabs] = useState(false);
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
  const selectedSectionTab = Math.max(
    0,
    sectionComments.findIndex((comment) => comment.id === activeCommentId),
  );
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

  useEffect(() => {
    const root = document.documentElement;
    const previous = root.style.getPropertyValue("--z-popover");
    root.style.setProperty("--z-popover", "90");
    return () => {
      if (previous) root.style.setProperty("--z-popover", previous);
      else root.style.removeProperty("--z-popover");
    };
  }, []);

  useEffect(() => {
    const row = sectionTabRowRef.current;
    if (!row || sectionComments.length < 2 || typeof ResizeObserver === "undefined") {
      setCompactSectionTabs(false);
      return;
    }
    const measure = () => {
      const tabWidth = Math.max(0, row.clientWidth - 36) / sectionComments.length;
      setCompactSectionTabs(tabWidth < 76);
    };
    const observer = new ResizeObserver(measure);
    observer.observe(row);
    measure();
    return () => observer.disconnect();
  }, [sectionComments.length]);

  const setComposerElement = useCallback((element: HTMLDivElement | null) => {
    composerRef.current = element;
    setFloating(element);
  }, [setFloating]);

  useEffect(() => {
    const handleOutsidePointerDown = (event: PointerEvent) => {
      if (!(event.target instanceof Node)) return;
      if (composerRef.current?.contains(event.target) || openerRef.current?.contains(event.target)) return;
      if (event.target instanceof Element && event.target.closest(".comment-type-dropdown")) return;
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
      <div className="relative flex min-h-[88px] w-[480px] min-w-0 max-h-full max-w-full flex-col gap-1.5 overflow-hidden rounded-2xl bg-card p-1.5 text-xs/4 [font-synthesis:none] wrap-anywhere antialiased">
        {sectionComments.length > 0 && (
          <div ref={sectionTabRowRef} className="flex min-w-0 items-center gap-1 px-1 pt-1">
            {sectionComments.length > 1 && (
              <Tabs
                idPrefix={`comment-thread-${sectionComments[0].id}`}
                selectedIndex={selectedSectionTab}
                onSelect={(index) => {
                  const comment = sectionComments[index];
                  if (comment) onSelectSectionComment(comment);
                }}
                size="compact"
                className="min-w-0 flex-1"
              >
                {sectionComments.map((comment, index) => {
                  const TabTypeDot = ({ size = 8 }: { size?: number }) => (
                    <span
                      aria-hidden="true"
                      className="grid shrink-0 place-items-center rounded-full text-[8px] leading-none text-[#101011]"
                      style={{
                        width: size,
                        height: size,
                        backgroundColor: COMMENT_TYPE_PRESENTATION[comment.type].color,
                      }}
                    >
                      {sectionComments.length > 3 ? index + 1 : ""}
                    </span>
                  );
                  return (
                    <TabsItem
                      key={comment.id}
                      index={index}
                      icon={TabTypeDot}
                      label={compactSectionTabs ? "" : commentPreview(comment.body, index)}
                      aria-label={commentPreview(comment.body, index)}
                      title={comment.body || `Comment ${index + 1}`}
                      className="max-w-28 overflow-hidden px-1.5 text-[10px] [&>span]:min-w-0 [&>span]:text-[10px] [&>span>span]:text-[10px] [&>span>span]:truncate"
                    />
                  );
                })}
              </Tabs>
            )}
            <Button
              type="button"
              variant="ghost"
              size="icon-compact"
              aria-label="Add another comment to this section"
              className="ml-auto size-7 shrink-0 rounded-lg text-fg-muted hover:text-fg-body"
              onClick={(event) => {
                const anchor = sectionComments[0]?.anchor;
                if (anchor) onAddSectionComment(anchor, event.currentTarget);
              }}
            >
              <HugeiconsIcon icon={PlusIcon} size={14} strokeWidth={1.8} aria-hidden="true" />
            </Button>
          </div>
        )}
        <div className="min-w-0 p-1">
          <div className="comment-composer-tag-float float-left mr-1 mb-0">
          <DropdownMenu>
            <DropdownTrigger
              render={
                <Button
                  type="button"
                  variant="ghost"
                  size="compact"
                  aria-label={COMMENT_TYPE_PRESENTATION[type].label
                    ? `Comment type: ${COMMENT_TYPE_PRESENTATION[type].label}`
                    : "Add comment type"}
                  className={`h-6 min-w-6 shrink-0 self-start rounded-[7px] px-1.5 text-[11px] ${COMMENT_TYPE_PRESENTATION[type].trigger}`}
                >
                  {!COMMENT_TYPE_PRESENTATION[type].label
                    ? <HugeiconsIcon icon={PlusIcon} size={13} strokeWidth={1.8} aria-hidden="true" />
                    : COMMENT_TYPE_PRESENTATION[type].label}
                </Button>
              }
            />
            <DropdownContent
              checkedIndex={COMMENT_TYPES.indexOf(type)}
              side="bottom"
              popupClassName="comment-type-dropdown w-40 min-w-40"
            >
              {COMMENT_TYPES.map((option, index) => (
                <MenuItem
                  key={option}
                  index={index}
                  label={COMMENT_TYPE_PRESENTATION[option].label ?? "No tag"}
                  checked={type === option}
                  onSelect={() => onTypeChange(option)}
                />
              ))}
            </DropdownContent>
          </DropdownMenu>
          </div>
          <div className="min-w-0 overflow-visible" style={{ height: editorHeight }}>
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
          <div className="flex shrink-0 items-start justify-end gap-2 p-1.5">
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
