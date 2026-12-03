"use client";

import { useEffect, useRef, useState } from "react";
import { PanelLeftIcon } from "./icons";

export default function TopBar() {
  const sentinelRef = useRef<HTMLDivElement>(null);
  const [scrolled, setScrolled] = useState(false);

  useEffect(() => {
    const sentinel = sentinelRef.current;
    if (!sentinel) return;
    const observer = new IntersectionObserver(
      ([entry]) => setScrolled(!entry.isIntersecting),
      { threshold: 0 }
    );
    observer.observe(sentinel);
    return () => observer.disconnect();
  }, []);

  return (
    <>
      <div
        className={`items-center flex min-h-12 relative z-15 py-2 px-5 gap-2 backdrop-blur-[12px] bg-[#101011D1] mx-px rounded-t-[15px] sticky top-0 transition-[border-color] duration-150 ease-[var(--ease-out)] border-b border-b-solid ${
          scrolled ? "border-b-[#28282A]" : "border-b-transparent"
        }`}
      >
        <div className="items-center flex justify-center shrink-0 rounded-lg [box-shadow:#333335_0px_0px_0px_1px_inset] size-[30px] transition-colors duration-100 hover:bg-[#EBEAE60F]">
          <PanelLeftIcon size={15} className="text-[#B3B2AF]" />
        </div>
      </div>
      <div ref={sentinelRef} aria-hidden="true" className="h-px w-full" />
    </>
  );
}
