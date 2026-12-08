// Responsibility: Composes comment repository, editor, navigation, and deletion workflows.

import { useCallback, useState } from "react";
import { useComments } from "../components/CommentProvider";
import { useCommentEditor } from "./useCommentEditor";
import { useCommentEscapeDismissal } from "./useCommentEscapeDismissal";
import { useCommentNavigation } from "./useCommentNavigation";

export function useCommentInteractions(pathname: string) {
  const [panelOpen, setPanelOpen] = useState(false);
  const commands = useComments();
  const editor = useCommentEditor(pathname, commands);
  const navigate = useCommentNavigation(
    pathname,
    commands.comments,
    commands.status === "ready",
    editor.edit,
    () => setPanelOpen(true),
  );
  const closePanel = useCallback(() => setPanelOpen(false), []);
  const restorePanelFocus = useCallback(() => {
    setPanelOpen(false);
    window.setTimeout(() => {
      if (editor.opener?.isConnected) editor.opener.focus();
    }, 0);
  }, [editor.opener]);

  useCommentEscapeDismissal({
    panelOpen,
    editorOpen: editor.draft !== null,
    closePanel: restorePanelFocus,
    closeEditor: () => void editor.close({ restoreFocus: true }),
  });

  return {
    comments: commands.comments,
    status: commands.status,
    error: commands.error,
    removeComment: commands.remove,
    editor,
    panel: { isOpen: panelOpen, open: setPanelOpen, close: closePanel },
    navigate,
  };
}
