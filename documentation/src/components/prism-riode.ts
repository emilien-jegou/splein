import { Prism } from "prism-react-renderer";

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

  // prism-react-renderer's Prism bundle ships only a handful of grammars —
  // no bash, no toml. A missing grammar makes Prism.tokenize throw.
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
    punctuation: /[={}\[\],.]/,
  };

  Prism.hooks.add("before-tokenize", (env) => {
    if (typeof env.code !== "string") {
      console.error("RIODE_HOOK_DEBUG non-string code:", JSON.stringify(env.code));
    }
  });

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
