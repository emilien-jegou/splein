import { Highlight, themes, Prism } from "prism-react-renderer";
import { ensureRioeGrammar } from "./prism-riode";
import type { ReactNode } from "react";

/**
 * MDX `code` mapping: fenced blocks (```lang) get prism highlighting,
 * inline code passes through untouched — the prose layer styles it.
 */
export default function MdxCode({
  className,
  children,
}: {
  className?: string;
  children?: ReactNode;
}) {
  const source = typeof children === "string" ? children : "";
  const match = /language-([\w-]+)/.exec(className || "");

  if (!source.includes("\n")) {
    return <code className={className}>{children}</code>;
  }

  ensureRioeGrammar();
  const requested = match?.[1] ?? "riode";
  // the view! DSL mis-parses under stock rust; our grammar covers both
  const language = requested === "rust" ? "riode" : requested;
  const grammar = Prism.languages[language];
  if (!grammar) {
    return (
      <pre>
        <code className={className}>{source}</code>
      </pre>
    );
  }

  return (
    <Highlight
      theme={themes.nightOwl}
      code={source.replace(/\n$/, "")}
      language={language}
    >
      {({ tokens, getTokenProps }) => (
        <>
          {tokens.map((line, i) => (
            <span key={i}>
              {line.map((token, key) => (
                <span key={key} {...getTokenProps({ token })} />
              ))}
              {"\n"}
            </span>
          ))}
        </>
      )}
    </Highlight>
  );
}
