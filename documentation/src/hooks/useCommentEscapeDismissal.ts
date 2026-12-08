// Responsibility: Dismisses the topmost active comment surface on Escape.

import { useEffect, useRef } from "react";

type EscapeDismissal = {
  panelOpen: boolean;
  editorOpen: boolean;
  closePanel: () => void;
  closeEditor: () => void;
};

export function useCommentEscapeDismissal({
  panelOpen,
  editorOpen,
  closePanel,
  closeEditor,
}: EscapeDismissal) {
  const dismiss = useRef({ closePanel, closeEditor });
  dismiss.current = { closePanel, closeEditor };

  useEffect(() => {
    if (!panelOpen && !editorOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (editorOpen) dismiss.current.closeEditor();
      else dismiss.current.closePanel();
    };
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [editorOpen, panelOpen]);
}
