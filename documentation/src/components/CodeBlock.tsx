import { Highlight, themes } from "prism-react-renderer";
import { ensureRioeGrammar } from "./prism-riode";

interface CodeBlockProps {
  code: string;
}

export default function CodeBlock({ code }: CodeBlockProps) {
  ensureRioeGrammar();
  return (
    <Highlight theme={themes.nightOwl} code={code} language="riode">
      {({ tokens, getLineProps, getTokenProps }) => (
        <pre className="tab-4 py-3.5 px-4 overflow-x-auto whitespace-pre text-[13.5px] leading-[160%] text-[#D4D3CF]">
          {tokens.map((line, i) => (
            <div key={i} {...getLineProps({ line })}>
              {line.map((token, key) => (
                <span key={key} {...getTokenProps({ token })} />
              ))}
            </div>
          ))}
        </pre>
      )}
    </Highlight>
  );
}
