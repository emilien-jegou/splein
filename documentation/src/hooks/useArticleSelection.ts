// Responsibility: Tracks valid text selections within documentation article content.

import { useEffect, useState } from "react";
import type { VirtualElement } from "@floating-ui/react";
import { makeAnchor } from "@/lib/comment-store";

export type ArticleSelection = {
  anchor: NonNullable<ReturnType<typeof makeAnchor>>;
  rect: DOMRect;
  range: Range;
  reference: VirtualElement;
} | null;

export function useArticleSelection(disabled: boolean) {
  const [selection, setSelection] = useState<ArticleSelection>(null);

  useEffect(() => {
    const updateSelection = (event: Event) => {
      if (event.target instanceof Element && event.target.closest("[data-comment-toolbar]")) return;
      const current = document.getSelection();
      const anchor = current ? makeAnchor(current) : null;
      if (
        !current
        || !anchor
        || disabled
        || !current.anchorNode
        || !document.querySelector("[data-comment-content]")?.contains(current.anchorNode)
      ) {
        setSelection(null);
        return;
      }
      const selectedRange = current.getRangeAt(0);
      if (!current.focusNode) {
        setSelection(null);
        return;
      }
      const endRange = document.createRange();
      endRange.setStart(current.focusNode, current.focusOffset);
      endRange.collapse(true);
      const endRect = endRange.getBoundingClientRect();
      const rect = endRect.height > 0
        ? endRect
        : selectedRange.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        setSelection(null);
        return;
      }
      const scrollRoot = document.querySelector<HTMLElement>("[data-scroll-root]");
      const visibleBounds = scrollRoot?.getBoundingClientRect()
        ?? new DOMRect(0, 0, window.innerWidth, window.innerHeight);
      if (
        rect.bottom < visibleBounds.top
        || rect.top > visibleBounds.bottom
        || rect.right < visibleBounds.left
        || rect.left > visibleBounds.right
      ) {
        setSelection(null);
        return;
      }
      const range = selectedRange.cloneRange();
      const caret = endRange.cloneRange();
      const article = document.querySelector("[data-comment-content]") ?? undefined;
      setSelection({
        anchor,
        rect,
        range,
        reference: {
          getBoundingClientRect: () => {
            const endBounds = caret.getBoundingClientRect();
            return endBounds.height > 0 ? endBounds : range.getBoundingClientRect();
          },
          contextElement: article,
        },
      });
    };
    // Starting a selection hides any previous trigger; the new one only lands
    // when the gesture ends. `selectionchange` is deliberately not listened to,
    // because it fires throughout the drag and would mount the trigger mid-swipe.
    const beginSelection = (event: Event) => {
      if (event.target instanceof Element && event.target.closest("[data-comment-toolbar]")) return;
      setSelection(null);
    };
    document.addEventListener("pointerdown", beginSelection);
    document.addEventListener("mouseup", updateSelection);
    document.addEventListener("pointerup", updateSelection);
    document.addEventListener("keyup", updateSelection);
    document.addEventListener("scroll", updateSelection, true);
    window.addEventListener("resize", updateSelection);
    return () => {
      document.removeEventListener("pointerdown", beginSelection);
      document.removeEventListener("mouseup", updateSelection);
      document.removeEventListener("pointerup", updateSelection);
      document.removeEventListener("keyup", updateSelection);
      document.removeEventListener("scroll", updateSelection, true);
      window.removeEventListener("resize", updateSelection);
    };
  }, [disabled]);

  return [selection, setSelection] as const;
}
