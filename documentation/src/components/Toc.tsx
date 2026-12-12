"use client";

// Responsibility: Reads the article outline, tracks the in-view section, and wires jump/scroll-spy state into the on-page appendix.

import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import Appendix, { type AppendixGroup } from "./appendix/Appendix";

type Heading = { id: string; text: string; depth: number };

// How far below the card's top edge a heading has to be before it counts as
// the section being read: the sticky top bar is 48px, plus a line of breathing
// room, so the marker lands on the heading you can actually see.
const ACTIVE_OFFSET = 96;

// Where a jumped-to heading lands: clear of the 48px sticky bar, with the
// design's 24px of air above the heading.
const JUMP_OFFSET = 72;

// How long a programmatic scroll owns the marker when `scrollend` is absent.
const SCROLL_SETTLE_MS = 900;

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

/** The reference composition: the first and last groups taper to three ticks,
 *  the middle groups carry the five-tick body. A long outline falls back to the
 *  tapered body everywhere so the fixed block still fits the viewport. */
function tickCount(index: number, total: number) {
  if (total > 12) return 3;
  return index === 0 || index === total - 1 ? 3 : 5;
}

function TocList({ headings }: { headings: Heading[] }) {
  const [activeIndex, setActiveIndex] = useState(0);
  const [activePeak, setActivePeak] = useState(0);
  const spyMuted = useRef(false);
  const spyToken = useRef(0);
  const measureRef = useRef<() => void>(() => {});
  const settleTimer = useRef<number | undefined>(undefined);

  const groups = useMemo<AppendixGroup[]>(() => {
    let nextTick = 0;
    return headings.map((heading, index) => {
      const ticks = tickCount(index, headings.length);
      const group = {
        id: heading.id,
        text: heading.text,
        ticks,
        firstTick: nextTick,
      };
      nextTick += ticks;
      return group;
    });
  }, [headings]);

  // The peak moves through the section's tick interval as the reading marker
  // travels from this heading to the next, rather than snapping at each heading.
  useEffect(() => {
    const root = scrollRoot();
    let frame = 0;

    const measure = () => {
      frame = 0;
      if (spyMuted.current) return;
      const top = (root ? root.getBoundingClientRect().top : 0) + ACTIVE_OFFSET;
      let current = 0;
      const positions = headings.map(({ id }) =>
        document.getElementById(id)?.getBoundingClientRect().top ?? Number.POSITIVE_INFINITY
      );
      for (let i = 0; i < headings.length; i += 1) {
        if (positions[i] <= top) current = i;
        else break;
      }
      setActiveIndex(current);
      const start = groups[current]?.firstTick ?? 0;
      const end = groups[current + 1]?.firstTick ?? start;
      const sectionStart = positions[current];
      const nextHeading = positions[current + 1];
      const progress = Number.isFinite(nextHeading) && nextHeading > sectionStart
        ? Math.min(1, Math.max(0, (top - sectionStart) / (nextHeading - sectionStart)))
        : 0;
      setActivePeak(start + (end - start) * progress);
    };

    const schedule = () => {
      if (frame === 0) frame = requestAnimationFrame(measure);
    };

    measureRef.current = measure;
    measure();
    const target = root ?? window;
    target.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      if (frame !== 0) cancelAnimationFrame(frame);
      target.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
      measureRef.current = () => {};
    };
  }, [groups, headings]);

  useEffect(() => () => {
    if (settleTimer.current !== undefined) {
      window.clearTimeout(settleTimer.current);
    }
  }, []);

  const jump = useCallback(
    (event: React.MouseEvent<HTMLAnchorElement>, index: number) => {
      const heading = headings[index];
      const el = heading ? document.getElementById(heading.id) : null;
      const root = scrollRoot();
      if (!el || !root) return;
      event.preventDefault();

      // The click owns the marker until the scroll settles: the peak travels
      // to the clicked group instead of bouncing through every section.
      spyMuted.current = true;
      const token = spyToken.current + 1;
      spyToken.current = token;
      setActiveIndex(index);
      setActivePeak(groups[index]?.firstTick ?? 0);

      const top =
        el.getBoundingClientRect().top -
        root.getBoundingClientRect().top +
        root.scrollTop -
        JUMP_OFFSET;
      const smooth = !window.matchMedia("(prefers-reduced-motion: reduce)")
        .matches;
      root.scrollTo({
        top: Math.max(0, top),
        behavior: smooth ? "smooth" : "auto",
      });
      history.replaceState(null, "", `#${heading.id}`);

      if (settleTimer.current !== undefined) {
        window.clearTimeout(settleTimer.current);
      }

      const resume = () => {
        if (!spyMuted.current || token !== spyToken.current) return;
        spyMuted.current = false;
        root.removeEventListener("scrollend", resume);
        if (settleTimer.current !== undefined) {
          window.clearTimeout(settleTimer.current);
          settleTimer.current = undefined;
        }
        measureRef.current();
      };

      root.addEventListener("scrollend", resume, { once: true });
      settleTimer.current = window.setTimeout(
        resume,
        smooth ? SCROLL_SETTLE_MS : 0
      );
    },
    [groups, headings]
  );

  return (
    <Appendix groups={groups} activeIndex={activeIndex} activePeak={activePeak} onJump={jump} />
  );
}
