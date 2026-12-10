"use client";

// The card's top bar: sticky inside the scrolling card, translucent while
// content passes under it, gaining its bottom hairline only once it does —
// the border exists where content actually overlaps the chrome, not always.

import { useEffect, useRef, useState } from "react";
import { SidebarTrigger, useSidebar } from "@/components/ui/sidebar";
import { Search01Icon } from "./icons";
import RiodeLogo from "./RiodeLogo";

export default function TopBar() {
  const { open } = useSidebar();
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
        className={`sticky top-0 z-15 mx-px mt-px flex min-h-12 items-center justify-between gap-2 border-b border-b-solid bg-[#101011D1] px-3.5 py-2.5 backdrop-blur-[12px] transition-[border-color] duration-150 ease-[var(--ease-out)] ${
          scrolled ? "border-b-[#28282A]" : "border-b-transparent"
        }`}
      >
        <div className="flex items-center gap-2">
          {!open && <SidebarTrigger size="icon-compact" className="rounded-lg [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover" />}
          {open && <RiodeLogo />}
          {open && <SidebarTrigger size="icon-compact" className="rounded-lg [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover" />}
        </div>
        <div className="flex items-center gap-3">
          <button type="button" onClick={() => window.dispatchEvent(new Event("riode:open-search"))} className="flex h-7 items-center gap-1.5 rounded-[10px] px-1.5 [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover" aria-label="Search documentation">
            <Search01Icon size={16} className="text-[#878684]" />
            <span className="text-sm text-[#878684]">Search</span>
            <kbd className="rounded-md bg-[#EBEAE608] px-1.5 py-1 font-mono text-xs text-[#878684]">Ctrl K</kbd>
          </button>
          <button type="button" data-open-comments onClick={(event) => window.dispatchEvent(new CustomEvent("riode:open-comments", { detail: event.currentTarget }))} className="grid size-7 place-items-center rounded-[10px] text-[#878684] [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover" aria-label="Open comments">
            <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
              <path d="M21.96 12.5c0 4.7-3.5 8.5-9.96 8.5-1.6 0-3.1-.2-4.5-.7L3.7 22l.5-3.9A9 9 0 0 1 2 12.5C2 7.8 5.6 4 12 4s9.96 3.8 9.96 8.5Z" />
              <path d="M8.75 14.5h6.5M8.75 9.5h3.5" />
            </svg>
          </button>
        </div>
      </div>
      <div ref={sentinelRef} aria-hidden="true" className="h-px w-full" />
    </>
  );
}
