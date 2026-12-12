// Build-time rewrite of MDX fenced blocks into the design's code panel.
//
// Astro hands a mapped `pre` component a slot, not the code string, so the
// component map cannot highlight a fenced block — the tree has to be rewritten
// before it becomes JSX. That is what this plugin does: every
// `pre > code.language-*` becomes the panel div + a `pre` of tinted spans, the
// exact markup the React CodeBlock produces for hand-authored snippets.

import {
  PANEL_CLASS,
  PRE_CLASS,
  normalizeLanguage,
  styleAttr,
  tokenize,
} from "./prism-riode.ts";

interface HastNode {
  type: string;
  tagName?: string;
  properties?: Record<string, unknown>;
  children?: HastNode[];
  value?: string;
}

interface Element {
  type: "element";
  tagName: string;
  properties: Record<string, unknown>;
  children: HastNode[];
}

function element(
  tagName: string,
  properties: Record<string, unknown>,
  children: HastNode[]
): Element {
  return { type: "element", tagName, properties, children };
}

function text(value: string): HastNode {
  return { type: "text", value };
}

function classList(node: HastNode): string[] {
  const value = node.properties?.className;
  if (Array.isArray(value)) return value.map(String);
  if (typeof value === "string") return value.split(/\s+/);
  return [];
}

function textOf(node: HastNode): string {
  if (node.type === "text") return node.value ?? "";
  return (node.children ?? []).map(textOf).join("");
}

/** Fence language from `language-rust` / `language-rust,no_run`. */
function languageOf(node: HastNode): string {
  for (const name of classList(node)) {
    const match = /^language-([\w-]+)/.exec(name);
    if (match) return match[1];
  }
  return "";
}

function isCodeBlock(node: HastNode): boolean {
  return (
    node.type === "element" &&
    node.tagName === "pre" &&
    (node.children ?? []).length === 1 &&
    node.children![0].type === "element" &&
    node.children![0].tagName === "code"
  );
}

/** Rustdoc hides a line from the reader with a leading `# `; drop those. */
function stripHiddenLines(source: string): string {
  return source
    .split("\n")
    .filter((line) => !/^#\s/.test(line))
    .join("\n");
}

export function rehypeCodePanel() {
  return (tree: HastNode) => {
    const rewrite = (node: HastNode) => {
      if (!node.children) return;
      node.children = node.children.map((child) => {
        if (isCodeBlock(child)) {
          const code = child.children![0];
          const rawLanguage = languageOf(code);
          const language = rawLanguage || "riode";
          const resolved = normalizeLanguage(language);
          const source = resolved === "riode" ? stripHiddenLines(textOf(code)) : textOf(code);

          const lines = tokenize(source.replace(/\n$/, ""), language).map((tokens) =>
            element(
              "div",
              {},
              tokens.map((token) => {
                const style = styleAttr(token.style);
                return element("span", style ? { style } : {}, [text(token.text)]);
              })
            )
          );

          return element(
            "div",
            { className: `${PANEL_CLASS} my-5`.split(/\s+/), dataCommentText: true },
            [
              element(
                "pre",
                {
                  className: PRE_CLASS.split(/\s+/),
                  dataCodeBlock: "",
                  dataCodeLanguage: rawLanguage,
                },
                lines
              ),
            ]
          );
        }
        rewrite(child);
        return child;
      });
    };
    rewrite(tree);
  };
}
