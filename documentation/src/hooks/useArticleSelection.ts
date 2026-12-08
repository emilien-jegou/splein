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
      const rect = selectedRange.getBoundingClientRect();
      if (rect.width === 0 && rect.height === 0) {
        setSelection(null);
        return;
      }
      const range = selectedRange.cloneRange();
      const article = document.querySelector("[data-comment-content]") ?? undefined;
      setSelection({
        anchor,
        rect,
        range,
        reference: {
          getBoundingClientRect: () => range.getBoundingClientRect(),
          contextElement: article,
        },
      });
    };
    document.addEventListener("mouseup", updateSelection);
    document.addEventListener("keyup", updateSelection);
    document.addEventListener("selectionchange", updateSelection);
    return () => {
      document.removeEventListener("mouseup", updateSelection);
      document.removeEventListener("keyup", updateSelection);
      document.removeEventListener("selectionchange", updateSelection);
    };
  }, [disabled]);

  return [selection, setSelection] as const;
}
