// One highlighter for both code paths: the rehype plugin that rewrites MDX
// fenced blocks at build time (mdx/rehype-code-panel.ts) and the React
// CodeBlock the section shells render. Keeping the grammar, the theme and the
// class strings here is what stops the two from drifting apart.
//
// Prism comes from prism-react-renderer, whose bundle ships only a handful of
// grammars (no bash, no toml) — a missing grammar makes Prism.tokenize throw,
// so the ones the docs use are declared below.

import { Prism, themes } from "prism-react-renderer";

/** The panel and its inner `pre`, from the design. */
export const PANEL_CLASS =
  "overflow-clip rounded-xl bg-[#131314] shadow-[#28282A_0px_0px_0px_1px_inset]";
export const PRE_CLASS =
  "[tab-size:4] py-3.5 px-4 overflow-x-auto whitespace-pre font-mono text-[13.5px] leading-[160%] text-[#D4D3CF]";

/**
 * The riode view! DSL as a first-class grammar.
 *
 * Do NOT derive from Prism's bundled `rust` — prism-react-renderer ships a
 * placeholder for it (rust.keyword is an array), not a real grammar.
 */
const KEYWORDS =
  "\\b(?:as|async|await|break|const|continue|crate|dyn|else|enum|extern|false|fn|for|if|impl|in|let|loop|match|mod|move|mut|pub|ref|return|self|static|struct|super|trait|true|type|unsafe|use|where|while)\\b";

let registered = false;

export function ensureRioeGrammar() {
  if (registered) return;
  registered = true;

  Prism.languages.bash = {
    comment: { pattern: /#.*/, greedy: true },
    string: [
      { pattern: /"(?:[^"\\]|\\.)*"/, greedy: true },
      { pattern: /'(?:[^'\\]|\\.)*'/, greedy: true },
    ],
    command: {
      pattern: /(^|\s)(?:cargo|rustc|nix|git|curl|sh|bash|dev|just|nu)\b/,
      lookbehind: true,
      alias: "function",
    },
    parameter: {
      pattern: /(^|\s)--?[a-z][\w-]*/i,
      lookbehind: true,
      alias: "attr-name",
    },
    operator: /[|&<>;]+/,
    punctuation: /[(){}[\]]/,
  };
  Prism.languages.toml = {
    comment: { pattern: /#.*/, greedy: true },
    table: {
      pattern: /^\s*\[[^\]]*\]/m,
      alias: "tag",
    },
    string: [
      { pattern: /"""[\s\S]*?"""/, greedy: true },
      { pattern: /"(?:[^"\\]|\\.)*"/, greedy: true },
      { pattern: /'(?:[^'\\]|\\.)*'/, greedy: true },
    ],
    keyword: /^\s*[A-Za-z0-9_.-]+\s*(?==)/m,
    number: /\b\d[\d_]*(?:\.\d+)?\b/,
    boolean: /\b(?:true|false)\b/,
    punctuation: /[={}[\],.]/,
  };

  Prism.languages.riode = {
    comment: [
      { pattern: /\/\/.*/, greedy: true },
      { pattern: /\/\*[\s\S]*?\*\//, greedy: true },
    ],
    string: [
      { pattern: /"(?:[^"\\]|\\.)*"/, greedy: true },
      { pattern: /r#*"(?:[^"]|"(?!#))*"#*/, greedy: true },
      { pattern: /'(?:[^'\\]|\\.)*'/, greedy: true },
    ],
    macro: {
      pattern: /\b[a-z_]\w*!/,
      alias: "keyword",
    },
    keyword: new RegExp(KEYWORDS),
    tag: {
      // <g, <text, <vec, </g, <for ... in
      pattern: /<\/?[a-z_][\w:-]*/,
      inside: {
        punctuation: /^<\/?/,
        tag: /[a-z_][\w:-]*$/,
      },
    },
    // Attribute names: matched as part of a whole attribute so no lookbehind
    // is needed — Prism's lookbehind emulation crashes on variable-length
    // patterns inside tokenized streams.
    attr: {
      pattern: /[a-z_][\w:-]*(?==)/,
      alias: "attr-name",
    },
    boolean: /\b(?:true|false)\b/,
    number: /\b0x[0-9a-fA-F_]+\b|\b\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?\b/,
    type: /\b[A-Z][A-Za-z0-9_]*\b/,
    function: /\b[a-z_]\w*(?=\s*\()/,
    operator: /->|=>|[-+*/%=<>!&|?.:]+/,
    punctuation: /[{}()[\];,#@]/,
  };
}

/** Fence names that have a grammar, normalized; `null` when there is none. */
export function normalizeLanguage(language: string): string | null {
  const name = language.toLowerCase();
  if (name === "riode" || name === "rust") return "riode";
  if (name === "bash" || name === "sh" || name === "shell") return "bash";
  if (name === "toml") return "toml";
  return null;
}

export interface Token {
  text: string;
  /** Inline style from the theme, camelCase (React-compatible). */
  style?: Record<string, string>;
}

type ThemeStyle = { types: string[]; style: Record<string, string> };

const THEME = themes.nightOwl as unknown as {
  plain: Record<string, string>;
  styles: ThemeStyle[];
};

function styleFor(types: string[]): Record<string, string> | undefined {
  for (let i = types.length - 1; i >= 0; i -= 1) {
    const match = THEME.styles.find((entry) => entry.types.includes(types[i]));
    if (match) return match.style;
  }
  return undefined;
}

interface PrismToken {
  type: string;
  content: string | (string | PrismToken)[];
}

function walk(node: string | PrismToken, types: string[], out: Token[]) {
  if (typeof node === "string") {
    out.push({ text: node, style: styleFor(types) });
    return;
  }
  const next = [...types, node.type];
  if (typeof node.content === "string") {
    out.push({ text: node.content, style: styleFor(next) });
    return;
  }
  for (const child of node.content) walk(child, next, out);
}

/**
 * Tokenizes `code` into lines of styled tokens. An unknown language yields one
 * unstyled token per line, so callers never have to branch.
 */
export function tokenize(code: string, language: string): Token[][] {
  const resolved = normalizeLanguage(language);
  const flat: Token[] = [];
  if (!resolved) {
    flat.push({ text: code });
  } else {
    ensureRioeGrammar();
    const tokens = Prism.tokenize(code, Prism.languages[resolved]) as unknown as (
      | string
      | PrismToken
    )[];
    for (const token of tokens) walk(token, [], flat);
  }

  // Split tokens on newlines: a token can span several lines (comments,
  // template bodies), and the renderers draw one row per line.
  const lines: Token[][] = [[]];
  for (const token of flat) {
    const parts = token.text.split("\n");
    parts.forEach((part, i) => {
      if (i > 0) lines.push([]);
      if (part.length > 0) lines[lines.length - 1].push({ text: part, style: token.style });
    });
  }
  return lines;
}

/** `Record<string, string>` to the CSS text of a `style` attribute. */
export function styleAttr(style: Record<string, string> | undefined): string | undefined {
  if (!style) return undefined;
  const css = Object.entries(style)
    .filter(([, value]) => typeof value === "string" && value.length > 0)
    .map(([key, value]) => {
      const prop = key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`);
      return `${prop}:${value}`;
    })
    .join(";");
  return css || undefined;
}
