"use client";

// Responsibility: Renders the on-page appendix and owns its pointer, focus, jump and peak-curve interactions.

import { useCallback, useEffect, useRef, useState, type CSSProperties, type FocusEvent, type MouseEvent, type PointerEvent } from "react";
import {
  motion,
  useReducedMotion,
  useSpring,
  type MotionStyle,
} from "motion/react";

export type AppendixGroup = {
  id: string;
  text: string;
  ticks: number;
  firstTick: number;
};

type AppendixProps = {
  groups: AppendixGroup[];
  activeIndex: number;
  onJump: (event: MouseEvent<HTMLAnchorElement>, index: number) => void;
};

type CSSVars = CSSProperties & Record<`--${string}`, string | number>;

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

/** `--gap` is read from the live computed style so the pointer-to-tick mapping
 *  stays correct while the column animates; the flex row gap is the resolved
 *  length, and the formula is the fallback for an unresolved calc. */
function currentGap(nav: HTMLElement, progress: number) {
  const raw = getComputedStyle(nav).getPropertyValue("--gap").trim();
  if (raw.endsWith("px")) {
    const value = Number.parseFloat(raw);
    if (Number.isFinite(value)) return value;
  }
  const list = nav.querySelector("ol");
  const rowGap = list
    ? Number.parseFloat(getComputedStyle(list).rowGap)
    : Number.NaN;
  return Number.isFinite(rowGap) ? rowGap : 8 - 2 * progress;
}

export default function Appendix({
  groups,
  activeIndex,
  onJump,
}: AppendixProps) {
  const navRef = useRef<HTMLElement>(null);
  const [expanded, setExpanded] = useState(false);
  const reducedMotion = useReducedMotion();

  // Motion's springs are the rAF loop: they write the two custom properties
  // frame by frame and rest when settled, without React state per frame.
  const peak = useSpring(0, reducedMotion
    ? { stiffness: 1000, damping: 100, mass: 1 }
    : { stiffness: 400, damping: 40, mass: 1 });
  const progress = useSpring(0, reducedMotion
    ? { stiffness: 1000, damping: 100, mass: 1 }
    : { stiffness: 260, damping: 32, mass: 1 });

  const totalTicks = groups.reduce(
    (total, group) => total + group.ticks,
    0
  );
  const lastTick = Math.max(0, totalTicks - 1);
  const stagger = Math.min(0.05, 0.35 / Math.max(1, groups.length - 1));

  const hovering = useRef(false);
  const focusInside = useRef(false);
  const focusedGroup = useRef(-1);
  const active = useRef(activeIndex);
  const hoverCapable = useRef(false);

  useEffect(() => {
    hoverCapable.current = window.matchMedia("(hover: hover)").matches;
  }, []);

  useEffect(() => {
    active.current = activeIndex;
    if (!hovering.current && !focusInside.current) {
      peak.set(groups[activeIndex]?.firstTick ?? 0);
    }
  }, [activeIndex, groups, peak]);

  useEffect(() => {
    progress.set(expanded ? 1 : 0);
  }, [expanded, progress]);

  const moveTo = useCallback(
    (groupIndex: number) => {
      const group = groups[groupIndex];
      if (group) peak.set(clamp(group.firstTick, 0, lastTick));
    },
    [groups, lastTick, peak]
  );

  const pointAt = useCallback(
    (clientY: number) => {
      const nav = navRef.current;
      if (!nav) return;
      const gap = currentGap(nav, progress.get());
      const top = nav.getBoundingClientRect().top;
      peak.set(clamp((clientY - top) / (1 + gap), 0, lastTick));
    },
    [lastTick, peak, progress]
  );

  const enter = (event: PointerEvent<HTMLElement>) => {
    if (!hoverCapable.current) return;
    hovering.current = true;
    setExpanded(true);
    pointAt(event.clientY);
  };

  const move = (event: PointerEvent<HTMLElement>) => {
    if (hovering.current) pointAt(event.clientY);
  };

  const leave = () => {
    if (!hovering.current) return;
    hovering.current = false;
    if (!focusInside.current) {
      setExpanded(false);
      moveTo(active.current);
    } else {
      moveTo(focusedGroup.current);
    }
  };

  const focus = (event: FocusEvent<HTMLElement>) => {
    const link = (event.target as HTMLElement).closest<HTMLElement>(
      "[data-group]"
    );
    if (!link) return;
    // Only keyboard focus pins the appendix open: a pointer click is already
    // covered by hover, and a touch tap must leave it retracted.
    let keyboard = true;
    try {
      keyboard = link.matches(":focus-visible");
    } catch {
      keyboard = true;
    }
    if (!keyboard) {
      focusInside.current = false;
      focusedGroup.current = -1;
      if (!hovering.current) setExpanded(false);
      return;
    }
    focusInside.current = true;
    focusedGroup.current = Number(link.dataset.group);
    setExpanded(true);
    moveTo(focusedGroup.current);
  };

  const blur = (event: FocusEvent<HTMLElement>) => {
    const next = event.relatedTarget;
    if (next instanceof Node && event.currentTarget.contains(next)) return;
    focusInside.current = false;
    focusedGroup.current = -1;
    if (hovering.current) return;
    setExpanded(false);
    moveTo(active.current);
  };

  const jump = (event: MouseEvent<HTMLAnchorElement>, index: number) => {
    onJump(event, index);
    moveTo(index);
  };

  return (
    <motion.nav
      ref={navRef}
      aria-label="On this page"
      data-appendix
      data-expanded={expanded ? "true" : "false"}
      onPointerEnter={enter}
      onPointerMove={move}
      onPointerLeave={leave}
      onFocus={focus}
      onBlur={blur}
      style={{
        "--t": progress,
        "--peak": peak,
        "--sg": String(stagger),
      } as unknown as MotionStyle}
      className="pointer-events-none fixed left-8 top-1/2 z-40 w-53.75 -translate-y-1/2 antialiased [font-synthesis:none] [--t:0] [--peak:0] [--min:calc(0.3_+_0.1_*_var(--t))] [--col:calc(56px_-_36px_*_var(--t))] [--gap:calc(8px_-_2px_*_var(--t))] [@media(max-width:900px)]:hidden"
    >
      {/* 1. Hit area. Retracted: just the tick column. Expanded: the full
             footprint plus blur padding, so moving toward a label never
             collapses it. */}
      <div
        data-hit
        className="pointer-events-auto absolute left-0 w-14 -inset-y-2 in-data-[expanded=true]:-left-12 in-data-[expanded=true]:w-[calc(100%+6rem)] in-data-[expanded=true]:-inset-y-8"
      />

      {/* 2. Blur + tint. Padding is the falloff zone; the mask removes every
             hard edge. */}
      <div
        aria-hidden="true"
        data-blur
        className="pointer-events-none absolute -inset-x-12 -inset-y-8 opacity-(--t) backdrop-blur-md bg-bg/40 [mask-image:linear-gradient(to_right,transparent,#000_48px,#000_calc(100%_-_48px),transparent),linear-gradient(to_bottom,transparent,#000_32px,#000_calc(100%_-_32px),transparent)] [mask-composite:intersect] [-webkit-mask-composite:source-in]"
      />

      {/* 3. Groups. --n on <i> is the global tick index; --n on the label is
             the index of its group's first tick. */}
      <ol className="relative m-0 flex list-none flex-col gap-(--gap) p-0">
        {groups.map((group, index) => (
          <li
            key={group.id}
            data-item
            style={{ "--i": index } as CSSVars}
          >
            <a
              href={`#${group.id}`}
              data-group={index}
              aria-current={index === activeIndex ? "location" : undefined}
              onClick={(event) => jump(event, index)}
              className="pointer-events-auto relative block"
            >
              <span
                aria-hidden="true"
                className="flex w-(--col) flex-col items-start gap-(--gap)"
              >
                {Array.from({ length: group.ticks }, (_, offset) => (
                  <i
                    key={offset}
                    className="tick"
                    style={{ "--n": group.firstTick + offset } as CSSVars}
                  />
                ))}
              </span>

              {/* Label: absolute overlay, centered on the group's first tick.
                     It never contributes to layout; --lt staggers the reveal. */}
              <span
                data-label
                className="absolute top-0 left-[calc(var(--col)_+_8px)] flex h-px items-center in-data-[expanded=false]:pointer-events-none [--lt:clamp(0,_calc(var(--t)_*_1.4_-_var(--i)_*_var(--sg)),_1)] opacity-(--lt) translate-x-[calc((1_-_var(--lt))_*_-8px)] motion-reduce:translate-x-0"
                style={{ "--n": group.firstTick } as CSSVars}
              >
                <span className="label-curve block max-w-[calc(215px_-_var(--col)_-_8px)] truncate whitespace-nowrap font-sans text-sm/[23.8px] tracking-[-0.176px]">
                  {group.text}
                </span>
              </span>
            </a>
          </li>
        ))}
      </ol>
    </motion.nav>
  );
}
