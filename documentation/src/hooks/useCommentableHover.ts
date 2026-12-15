// Responsibility: Tracks hovered documentation blocks that can become comment anchors.

import { useCallback, useEffect, useRef, useState } from "react";
import { makeAnchorForElement } from "@/lib/comment-store";
import { rememberPointerPoint } from "../lib/comment-pointer";

const COMMENTABLE_BLOCKS =
  "[data-comment-text], p, li, blockquote, h1, h2, h3, h4, h5, h6, pre, table, thead, tr, td, th";
const HOVER_EXIT_DELAY_MS = 600;

function isWithinBlockWidth(article: HTMLElement, block: HTMLElement, x: number, y: number) {
  const content = article.getBoundingClientRect();
  if (x < content.left || x > content.right) return false;
  return Array.from(block.getClientRects()).some((rect) => y >= rect.top && y <= rect.bottom);
}

function findBlockAtPoint(article: HTMLElement, event: PointerEvent) {
  const hit = document.elementFromPoint(event.clientX, event.clientY);
  const direct = hit instanceof Element ? hit.closest<HTMLElement>(COMMENTABLE_BLOCKS) : null;
  if (
    direct
    && article.contains(direct)
    && isCommentableTableTarget(direct)
    && direct.textContent?.trim()
    && isWithinBlockWidth(article, direct, event.clientX, event.clientY)
  ) return direct;

  return Array.from(article.querySelectorAll<HTMLElement>(COMMENTABLE_BLOCKS))
    .filter((block) =>
      isCommentableTableTarget(block)
      && !!block.textContent?.trim()
      && isWithinBlockWidth(article, block, event.clientX, event.clientY)
    )
    .sort((left, right) => {
      const a = left.getBoundingClientRect();
      const b = right.getBoundingClientRect();
      return a.width * a.height - b.width * b.height;
    })[0] ?? null;
}

function findNearbyBlockStart(article: HTMLElement, x: number, y: number) {
  return Array.from(article.querySelectorAll<HTMLElement>(COMMENTABLE_BLOCKS))
    .filter((block) => isCommentableTableTarget(block) && !!block.textContent?.trim())
    .map((block) => {
      const bounds = block.getBoundingClientRect();
      return { block, distance: Math.hypot(x - bounds.left, y - bounds.top) };
    })
    .filter(({ distance }) => distance <= 100)
    .sort((left, right) => left.distance - right.distance)[0]?.block ?? null;
}

function isCommentableTableTarget(block: HTMLElement) {
  const table = block.closest("table");
  return !table || block.matches("table, tr, thead, td, th");
}

function isNearTarget(target: HTMLElement, x: number, y: number) {
  const bounds = target.getBoundingClientRect();
  const icon = {
    left: bounds.left - 44,
    right: bounds.left - 8,
    top: bounds.top,
    bottom: bounds.top + 36,
  };
  return x >= icon.left - 100
    && x <= icon.right + 100
    && y >= icon.top - 100
    && y <= icon.bottom + 100;
}

export function useCommentableHover(disabled: boolean) {
  const [target, setTarget] = useState<HTMLElement | null>(null);
  const [targetKey, setTargetKey] = useState(0);
  const [previewActive, setPreviewActive] = useState(false);
  const targetRef = useRef<HTMLElement | null>(null);
  const previewRef = useRef(false);
  const exitTimer = useRef<number | null>(null);

  const publishTarget = useCallback((next: HTMLElement | null) => {
    if (targetRef.current === next) return;
    targetRef.current = next;
    setTarget(next);
    setTargetKey((key) => key + 1);
    if (previewRef.current) {
      previewRef.current = false;
      setPreviewActive(false);
    }
  }, []);

  const cancelExit = useCallback(() => {
    if (exitTimer.current === null) return;
    window.clearTimeout(exitTimer.current);
    exitTimer.current = null;
  }, []);

  const clearTarget = useCallback(() => {
    cancelExit();
    publishTarget(null);
  }, [cancelExit, publishTarget]);

  const scheduleExit = useCallback(() => {
    cancelExit();
    exitTimer.current = window.setTimeout(() => {
      exitTimer.current = null;
      previewRef.current = false;
      setPreviewActive(false);
      publishTarget(null);
    }, HOVER_EXIT_DELAY_MS);
  }, [cancelExit, publishTarget]);

  const updatePreview = useCallback((active: boolean) => {
    if (active) {
      cancelExit();
    } else {
      scheduleExit();
    }
    if (previewRef.current === active) return;
    previewRef.current = active;
    setPreviewActive(active);
  }, [cancelExit, scheduleExit]);

  useEffect(() => {
    if (disabled) {
      clearTarget();
      return;
    }
    const article = document.querySelector<HTMLElement>("[data-comment-content]");
    if (!article) return;

    const updateFromPointer = (event: PointerEvent) => {
      rememberPointerPoint({ x: event.clientX, y: event.clientY });
      if (
        !(event.target instanceof Element)
        || event.target.closest("[data-comment-composer]")
        || event.buttons !== 0
      ) return;
      if (document.querySelector('[data-slot="command-menu"]')) {
        clearTarget();
        return;
      }
      const next = findBlockAtPoint(article, event)
        ?? findNearbyBlockStart(article, event.clientX, event.clientY);
      if (!next) {
        if (targetRef.current && isNearTarget(targetRef.current, event.clientX, event.clientY)) {
          cancelExit();
        } else {
          clearTarget();
        }
        return;
      }
      cancelExit();
      publishTarget(next);
    };

    const preserveHoverBridge = (event: PointerEvent) => {
      const destination = event.relatedTarget;
      if (
        destination instanceof Node
        && (
          targetRef.current?.contains(destination)
          || (destination instanceof Element && destination.closest("[data-comment-composer]"))
        )
      ) return;
      scheduleExit();
    };

    const beginSelection = () => {
      clearTarget();
    };

    const finishSelection = (event: PointerEvent) => {
      rememberPointerPoint({ x: event.clientX, y: event.clientY });
      if (!document.getSelection()?.isCollapsed) return;
      const next = findBlockAtPoint(article, event);
      if (next) publishTarget(next);
    };

    article.addEventListener("pointerdown", beginSelection);
    article.addEventListener("pointerup", finishSelection);
    article.addEventListener("pointerover", updateFromPointer);
    article.addEventListener("pointerout", preserveHoverBridge);
    document.addEventListener("pointermove", updateFromPointer);
    const menuObserver = new MutationObserver(() => {
      if (document.querySelector('[data-slot="command-menu"]')) clearTarget();
    });
    menuObserver.observe(document.body, { childList: true, subtree: true });
    return () => {
      cancelExit();
      menuObserver.disconnect();
      article.removeEventListener("pointerdown", beginSelection);
      article.removeEventListener("pointerup", finishSelection);
      article.removeEventListener("pointerover", updateFromPointer);
      article.removeEventListener("pointerout", preserveHoverBridge);
      document.removeEventListener("pointermove", updateFromPointer);
    };
  }, [cancelExit, clearTarget, disabled, publishTarget, scheduleExit]);

  useEffect(() => {
    if (!target || !previewActive) return;
    target.classList.add("doc-comment-target-preview");
    return () => target.classList.remove("doc-comment-target-preview");
  }, [previewActive, target]);

  if (!target) return null;
  const anchor = makeAnchorForElement(target);
  return anchor ? { target, anchor, updatePreview, key: targetKey } : null;
}
