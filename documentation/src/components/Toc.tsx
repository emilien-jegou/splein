"use client";

import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import { useEffect, useRef, useState } from "react";
import { useFluidHover, useRegisterFluidHoverItem } from "@/hooks/use-fluid-hover";
import { FluidHoverHighlight } from "@/components/fluid-hover-highlight";

type Heading = { id: string; text: string };

export default function Toc() {
  const [headings, setHeadings] = useState<Heading[]>([]);

  useEffect(() => {
    const els = Array.from(
      document.querySelectorAll<HTMLElement>(".prose-riode h2")
    );
    setHeadings(
      els.map((el, i) => ({
        id: el.id || (el.id = `h-${i}`),
        text: el.textContent || "",
      }))
    );
  }, []);

  if (headings.length === 0) return null;

  return <TocList headings={headings} />;
}

/** One fluid hover scope for the toc rows. */
function TocList({ headings }: { headings: { id: string; text: string }[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const hover = useFluidHover(ref);
  return (
    <>
      <div className={cn("mb-2 font-medium text-[#878684]", typeClass("caption"))}>
        On this page
      </div>
      <div className="relative">
        <FluidHoverHighlight hover={hover} className="rounded-lg bg-[#EBEAE60F]" />
        <div ref={ref} {...hover.handlers} className="border-l border-l-solid border-l-[#28282A]">
          {headings.map((h, i) => (
            <TocRow key={h.id} hover={hover} index={i} id={h.id} text={h.text} />
          ))}
        </div>
      </div>
    </>
  );
}

function TocRow({
  hover,
  index,
  id,
  text,
}: {
  hover: ReturnType<typeof useFluidHover>;
  index: number;
  id: string;
  text: string;
}) {
  const ref = useRef<HTMLAnchorElement>(null);
  useRegisterFluidHoverItem(hover.registerItem, index, ref);
  return (
    <a
      ref={ref}
      href={`#${id}`}
      className="block relative z-1 -ml-px py-1 px-3 border-l border-l-solid border-l-transparent hover:border-l-[#878684]"
    >
      <div className={cn("text-[#878684]", typeClass("caption"))}>{text}</div>
    </a>
  );
}