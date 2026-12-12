import { PRE_CLASS, tokenize } from "../../mdx/prism-riode";

interface CodeBlockProps {
  code: string;
  /** Fence language: `rust` is the view! DSL, so it maps onto the riode
   *  grammar; a language with no grammar renders untinted. */
  language?: string;
}

/** Hand-authored snippets (the section shells) share the tokenizer, the theme
 *  and the class strings with the MDX fenced blocks, so a snippet looks the
 *  same whichever side it came from. */
export default function CodeBlock({ code, language = "riode" }: CodeBlockProps) {
  return (
    <pre className={PRE_CLASS} data-code-block data-code-language={language}>
      {tokenize(code.replace(/\n$/, ""), language).map((tokens, i) => (
        <div key={i}>
          {tokens.map((token, key) => (
            <span key={key} style={token.style}>
              {token.text}
            </span>
          ))}
        </div>
      ))}
    </pre>
  );
}
