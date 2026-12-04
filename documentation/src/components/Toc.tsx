"use client";

import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import { useCallback, useEffect, useRef, useState } from "react";
import { useFluidHover, useRegisterFluidHoverItem } from "@/hooks/use-fluid-hover";
import { FluidHoverHighlight } from "@/components/fluid-hover-highlight";

type Heading = { id: string; text: string; depth: number };

// How far below the card's top edge a heading has to be before it counts as
// the section being read: the sticky top bar is 48px, plus a line of breathing
// room, so the marker lands on the heading you can actually see.
const ACTIVE_OFFSET = 96;

// Where a jumped-to heading lands: clear of the 48px sticky bar, with the
// design's 24px of air above the heading.
const JUMP_OFFSET = 72;

export default function Toc() {
  const [headings, setHeadings] = useState<Heading[]>([]);

  // A page's own outline is h2 + h3 under the article: the title is the only
  // h1, and the hand-authored section shells never use h2.
  useEffect(() => {
    const els = Array.from(
      document.querySelectorAll<HTMLElement>(".prose-riode h2, .prose-riode h3")
    );
    setHeadings(
      els.map((el, i) => ({
        id: el.id || (el.id = `h-${i}`),
        text: el.textContent || "",
        depth: el.tagName === "H3" ? 3 : 2,
      }))
    );
  }, []);

  if (headings.length === 0) return null;

  return <TocList headings={headings} />;
}

/** The card is the scroll root, not the document — every scroll measurement and
 *  every jump has to go through it. */
function scrollRoot(): HTMLElement | null {
  return document.querySelector<HTMLElement>("[data-scroll-root]");
}

/** One fluid hover scope for the toc rows, plus the active-section marker. */
function TocList({ headings }: { headings: Heading[] }) {
  const ref = useRef<HTMLDivElement>(null);
  const hover = useFluidHover(ref);
  const [active, setActive] = useState<string | null>(headings[0]?.id ?? null);

  // The active section is the last heading that has crossed the offset line.
  // Measured against the card's own scroll position, so it stays correct while
  // the doc root never moves.
  useEffect(() => {
    const root = scrollRoot();
    let frame = 0;

    const measure = () => {
      frame = 0;
      const top = (root ? root.getBoundingClientRect().top : 0) + ACTIVE_OFFSET;
      let current = headings[0]?.id ?? null;
      for (const heading of headings) {
        const el = document.getElementById(heading.id);
        if (!el) continue;
        if (el.getBoundingClientRect().top <= top) current = heading.id;
        else break;
      }
      setActive(current);
    };

    const schedule = () => {
      if (frame === 0) frame = requestAnimationFrame(measure);
    };

    measure();
    const target = root ?? window;
    target.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      if (frame !== 0) cancelAnimationFrame(frame);
      target.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, [headings]);

  const jump = useCallback((event: React.MouseEvent<HTMLAnchorElement>, id: string) => {
    const el = document.getElementById(id);
    const root = scrollRoot();
    if (!el || !root) return;
    event.preventDefault();
    const top =
      el.getBoundingClientRect().top -
      root.getBoundingClientRect().top +
      root.scrollTop -
      JUMP_OFFSET;
    const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    root.scrollTo({ top: Math.max(0, top), behavior: smooth ? "smooth" : "auto" });
    setActive(id);
    // Keep the address bar honest without letting the browser jump again.
    history.replaceState(null, "", `#${id}`);
  }, []);

  return (
    <>
      <div className={cn("mb-2 font-[550] text-[#878684]", typeClass("caption"))}>
        On this page
      </div>
      <div className="relative">
        <FluidHoverHighlight hover={hover} className="rounded-lg bg-[#EBEAE60F]" />
        <div ref={ref} {...hover.handlers} className="border-l border-l-solid border-l-[#28282A]">
          {headings.map((h, i) => (
            <TocRow
              key={h.id}
              hover={hover}
              index={i}
              id={h.id}
              text={h.text}
              depth={h.depth}
              isActive={h.id === active}
              onJump={jump}
            />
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
  depth,
  isActive,
  onJump,
}: {
  hover: ReturnType<typeof useFluidHover>;
  index: number;
  id: string;
  text: string;
  depth: number;
  isActive: boolean;
  onJump: (event: React.MouseEvent<HTMLAnchorElement>, id: string) => void;
}) {
  const ref = useRef<HTMLAnchorElement>(null);
  useRegisterFluidHoverItem(hover.registerItem, index, ref);
  return (
    <a
      ref={ref}
      href={`#${id}`}
      onClick={(event) => onJump(event, id)}
      aria-current={isActive ? "location" : undefined}
      className={cn(
        "block relative z-1 -ml-px py-1 pr-3 pl-3 border-l border-l-solid",
        isActive
          ? "border-l-[#EBEAE6]"
          : "border-l-transparent hover:border-l-[#878684]"
      )}
    >
      <div
        className={cn(
          "line-clamp-2 transition-colors duration-100",
          typeClass("subtitle"),
          isActive ? "text-[#EBEAE6] font-[600]" : "text-[#878684] font-[550]"
        )}
      >
        {text}
      </div>
    </a>
  );
}
