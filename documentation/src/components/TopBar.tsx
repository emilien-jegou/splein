"use client";

// The card's top bar: sticky inside the scrolling card, translucent while
// content passes under it, gaining its bottom hairline only once it does —
// the border exists where content actually overlaps the chrome, not always.

import { useEffect, useRef, useState } from "react";
import { SidebarTrigger } from "@/components/ui/sidebar";

export default function TopBar() {
  const sentinelRef = useRef<HTMLDivElement>(null);
  const [scrolled, setScrolled] = useState(false);

  useEffect(() => {
    const sentinel = sentinelRef.current;
    if (!sentinel) return;
    // The card scrolls, not the document, so the observer needs its root or
    // the sentinel never leaves the viewport.
    const root = sentinel.closest<HTMLElement>("[data-scroll-root]") ?? null;
    const observer = new IntersectionObserver(
      ([entry]) => setScrolled(!entry.isIntersecting),
      { threshold: 0, root }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, []);

  return (
    <>
      <div
        className={`sticky top-0 z-15 mx-px mt-px flex min-h-12 items-center gap-2 rounded-t-[15px] border-b border-b-solid bg-[#101011D1] px-5 py-2 backdrop-blur-[12px] transition-[border-color] duration-150 ease-[var(--ease-out)] ${
          scrolled ? "border-b-[#28282A]" : "border-b-transparent"
        }`}
      >
        <SidebarTrigger
          size="icon-compact"
          className="rounded-lg [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover"
        />
      </div>
      <div ref={sentinelRef} aria-hidden="true" className="h-px w-full" />
    </>
  );
}
