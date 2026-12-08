"use client";

// Responsibility: Provides Markdown-aware editing and syntax highlighting for comments.

import { markdown } from "@codemirror/lang-markdown";
import { HighlightStyle, syntaxHighlighting } from "@codemirror/language";
import { tags } from "@lezer/highlight";
import CodeMirror from "@uiw/react-codemirror";
import { EditorView } from "@codemirror/view";

const markdownHighlight = HighlightStyle.define([
  { tag: tags.heading, color: "var(--foreground)", fontWeight: "700" },
  { tag: tags.emphasis, fontStyle: "italic" },
  { tag: tags.strong, fontWeight: "700" },
  { tag: tags.link, color: "var(--foreground)", textDecoration: "underline" },
  { tag: tags.url, color: "var(--muted-foreground)" },
  { tag: tags.quote, color: "var(--muted-foreground)" },
  { tag: tags.monospace, fontFamily: "var(--font-mono)" },
  { tag: tags.list, color: "var(--muted-foreground)" },
]);

const editorTheme = EditorView.theme({
  "&": { backgroundColor: "transparent", color: "var(--color-fg)", fontSize: "0.875rem" },
  "&.cm-focused": { outline: "none" },
  ".cm-scroller": { fontFamily: "inherit", lineHeight: "1.5", backgroundColor: "transparent" },
  ".cm-content": { padding: "0.125rem 0.25rem", caretColor: "var(--color-fg)" },
  ".cm-cursor, .cm-dropCursor": { borderLeftColor: "var(--color-fg)" },
  ".cm-line": { padding: "0" },
  ".cm-gutters": { display: "none", backgroundColor: "transparent", border: "0" },
  ".cm-selectionBackground": { backgroundColor: "color-mix(in oklab, var(--comment-highlight) 30%, transparent)" },
});

const extensions = [
  markdown(),
  syntaxHighlighting(markdownHighlight),
  EditorView.lineWrapping,
];

export default function MarkdownCommentEditor({
  value,
  onChange,
}: {
  value: string;
  onChange: (value: string) => void;
}) {
  return (
    <CodeMirror
      value={value}
      onChange={onChange}
      extensions={extensions}
      theme={editorTheme}
      basicSetup={{
        lineNumbers: false,
        foldGutter: false,
        highlightActiveLine: false,
        highlightActiveLineGutter: false,
      }}
      onCreateEditor={(view) => view.contentDOM.focus({ preventScroll: true })}
      aria-label="Comment in Markdown"
      height="100%"
      maxHeight="100%"
      className="h-full min-h-0 min-w-0 flex-1 bg-transparent [&_.cm-editor]:!bg-transparent [&_.cm-scroller]:!bg-transparent [&_.cm-gutters]:!bg-transparent [&_.cm-editor]:outline-none"
    />
  );
}
