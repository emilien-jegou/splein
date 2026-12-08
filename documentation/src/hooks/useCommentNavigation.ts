// Responsibility: Resolves comment links and navigates to stored text anchors.

import { useEffect, useRef, useState } from "react";
import { findAnchor, type DocComment } from "@/lib/comment-store";

function focusAnchor(target: HTMLElement | null) {
  if (!target) return;
  const addedTabIndex = !target.hasAttribute("tabindex");
  if (addedTabIndex) target.setAttribute("tabindex", "-1");
  target.focus();
  if (addedTabIndex) {
    target.addEventListener("blur", () => target.removeAttribute("tabindex"), { once: true });
  }
}

function scrollToAnchor(comment: DocComment) {
  const root = document.querySelector("[data-comment-content]") ?? document;
  const target = findAnchor(comment.anchor, root);
  target?.scrollIntoView({
    behavior: window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "instant" : "smooth",
    block: "center",
  });
  focusAnchor(target);
  return target;
}

export function useCommentNavigation(
  pathname: string,
  comments: DocComment[],
  ready: boolean,
  onOpen: (comment: DocComment, source: HTMLElement) => void,
  onUnresolved: () => void,
) {
  const [pendingId, setPendingId] = useState<string | null>(null);
  const callbacks = useRef({ onOpen, onUnresolved });
  callbacks.current = { onOpen, onUnresolved };

  useEffect(() => {
    setPendingId(new URLSearchParams(window.location.search).get("comment"));
  }, [pathname]);

  useEffect(() => {
    if (!pendingId || !ready) return;
    const comment = comments.find(({ id }) => id === pendingId);
    if (!comment) {
      clearCommentQuery();
      setPendingId(null);
      return;
    }
    if (comment.page !== pathname) return;
    const target = scrollToAnchor(comment);
    if (target) callbacks.current.onOpen(comment, target);
    else callbacks.current.onUnresolved();
    clearCommentQuery();
    setPendingId(null);
  }, [comments, pathname, pendingId, ready]);

  return (comment: DocComment) => {
    if (comment.page !== pathname) {
      window.location.assign(`${comment.page}?comment=${encodeURIComponent(comment.id)}`);
      return;
    }
    scrollToAnchor(comment);
  };
}

function clearCommentQuery() {
  const url = new URL(window.location.href);
  url.searchParams.delete("comment");
  window.history.replaceState({}, "", url);
}
