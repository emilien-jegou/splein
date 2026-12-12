"use client";

// Responsibility: Renders comment Markdown as inert, safely escaped React content.

import type { ReactNode } from "react";

function inlineMarkdown(text: string): ReactNode[] {
  const parts = text.split(/(`[^`]+`|\*\*[^*]+\*\*|\*[^*]+\*|\[[^\]]+\]\([^)]+\))/g);
  return parts.map((part, index) => {
    if (part.startsWith("`") && part.endsWith("`")) return <code key={index} className="rounded bg-muted px-1">{part.slice(1, -1)}</code>;
    if (part.startsWith("**") && part.endsWith("**")) return <strong key={index}>{part.slice(2, -2)}</strong>;
    if (part.startsWith("*") && part.endsWith("*")) return <em key={index}>{part.slice(1, -1)}</em>;
    const link = /^\[([^\]]+)\]\((https?:\/\/[^)]+)\)$/.exec(part);
    if (link) return <a key={index} href={link[2]} rel="noreferrer noopener" target="_blank" className="underline">{link[1]}</a>;
    return part;
  });
}

export default function CommentMarkdown({ value }: { value: string }) {
  const blocks = value.split(/\n{2,}/);
  return (
    <div className="space-y-0 break-words text-[11px] leading-[142.857%] text-[#EBEAE6] [&_p]:m-0">
      {blocks.map((block, index) => (
        <p key={index}>{block.split("\n").map((line, lineIndex) => (
          <span key={lineIndex}>{lineIndex > 0 && <br />}{inlineMarkdown(line)}</span>
        ))}</p>
      ))}
    </div>
  );
}
