// Responsibility: Tracks hovered documentation blocks that can become comment anchors.

import { useCallback, useEffect, useRef, useState } from "react";
import { makeAnchorForElement } from "@/lib/comment-store";

const COMMENTABLE_BLOCKS =
  "[data-comment-text], p, li, blockquote, h1, h2, h3, h4, h5, h6, pre, td, th";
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
    && !direct.closest("table")
    && direct.textContent?.trim()
    && isWithinBlockWidth(article, direct, event.clientX, event.clientY)
  ) return direct;

  return Array.from(article.querySelectorAll<HTMLElement>(COMMENTABLE_BLOCKS))
    .filter((block) =>
      !block.closest("table")
      && !!block.textContent?.trim()
      && isWithinBlockWidth(article, block, event.clientX, event.clientY)
    )
    .sort((left, right) => {
      const a = left.getBoundingClientRect();
      const b = right.getBoundingClientRect();
      return a.width * a.height - b.width * b.height;
    })[0] ?? null;
}

export function useCommentableHover(disabled: boolean) {
  const [target, setTarget] = useState<HTMLElement | null>(null);
  const [previewActive, setPreviewActive] = useState(false);
  const targetRef = useRef<HTMLElement | null>(null);
  const previewRef = useRef(false);
  const exitTimer = useRef<number | null>(null);

  const publishTarget = useCallback((next: HTMLElement | null) => {
    if (targetRef.current === next) return;
    targetRef.current = next;
    setTarget(next);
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
      if (
        !(event.target instanceof Element)
        || event.target.closest("[data-comment-composer]")
        || event.buttons !== 0
      ) return;
      const next = findBlockAtPoint(article, event);
      if (!next) {
        clearTarget();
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
      if (!document.getSelection()?.isCollapsed) return;
      const next = findBlockAtPoint(article, event);
      if (next) publishTarget(next);
    };

    article.addEventListener("pointerdown", beginSelection);
    article.addEventListener("pointerup", finishSelection);
    article.addEventListener("pointerover", updateFromPointer);
    article.addEventListener("pointerout", preserveHoverBridge);
    document.addEventListener("pointermove", updateFromPointer);
    return () => {
      cancelExit();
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
  return anchor ? { target, anchor, updatePreview } : null;
}
