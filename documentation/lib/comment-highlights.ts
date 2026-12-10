// Responsibility: Applies and removes accessible DOM highlights for resolved comment anchors.

import { findAnchor, type DocComment } from "./comment-store";

export function unwrapHighlights(root: HTMLElement) {
  root.querySelectorAll<HTMLElement>("[data-comment-mark]").forEach((mark) => {
    mark.replaceWith(...Array.from(mark.childNodes));
  });
}

export function highlightQuote(
  root: HTMLElement,
  comment: DocComment,
  activate: (source: HTMLElement) => void,
): boolean {
  const target = findAnchor(comment.anchor, root);
  if (!target || target.closest("a, button")) return false;
  const walker = document.createTreeWalker(target, NodeFilter.SHOW_TEXT);
  const nodes: Text[] = [];
  let node: Node | null;
  while ((node = walker.nextNode())) nodes.push(node as Text);
  const joined = nodes.map((text) => text.data).join("");
  const start = joined.indexOf(comment.anchor.quote);
  if (start < 0) return false;
  const end = start + comment.anchor.quote.length;
  let position = 0;
  const slices = nodes.flatMap((text) => {
    const nodeStart = position;
    const nodeEnd = nodeStart + text.length;
    position = nodeEnd;
    const from = Math.max(start, nodeStart);
    const to = Math.min(end, nodeEnd);
    return from < to ? [{ text, from: from - nodeStart, to: to - nodeStart }] : [];
  });
  if (slices.length === 0) return false;
  let primaryMark: HTMLElement | null = null;
  slices.forEach(({ text, from, to }, index) => {
    const selected = text.splitText(from);
    selected.splitText(to - from);
    const mark = document.createElement("span");
    if (index === 0) {
      mark.setAttribute("role", "button");
      mark.setAttribute("tabindex", "0");
      mark.setAttribute("aria-label", `Open the comment on “${comment.anchor.quote}”`);
      primaryMark = mark;
    }
    mark.className = "doc-comment-highlight";
    mark.dataset.commentMark = comment.id;
    mark.addEventListener("click", () => {
      const source = primaryMark ?? mark;
      activate(source);
    });
    mark.addEventListener("keydown", (event) => {
      if (event.key !== "Enter" && event.key !== " ") return;
      event.preventDefault();
      activate(primaryMark ?? mark);
    });
    selected.replaceWith(mark);
    mark.append(selected);
  });
  return true;
}
