"use client";

import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";

import { useEffect, useState } from "react";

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

  return (
    <>
      <div className={cn("mb-2 font-medium text-[#878684]", typeClass("caption"))}>
        On this page
      </div>
      <div className="border-l border-l-solid border-l-[#28282A]">
        {headings.map((h) => (
          <a
            key={h.id}
            href={`#${h.id}`}
            className="block -ml-px py-1 px-3 border-l border-l-solid border-l-transparent hover:border-l-[#878684]"
          >
            <div className={cn("text-[#878684] hover:text-[#B3B2AF]", typeClass("caption"))}>
              {h.text}
            </div>
          </a>
        ))}
      </div>
    </>
  );
}