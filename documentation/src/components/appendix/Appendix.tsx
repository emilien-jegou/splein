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
  activePeak: number;
  onJump: (event: MouseEvent<HTMLAnchorElement>, index: number) => void;
};

type CSSVars = CSSProperties & Record<`--${string}`, string | number>;

const clamp = (value: number, min: number, max: number) =>
  Math.min(max, Math.max(min, value));

export default function Appendix({
  groups,
  activeIndex,
  activePeak,
  onJump,
}: AppendixProps) {
  const navRef = useRef<HTMLElement>(null);
  const [expanded, setExpanded] = useState(false);
  const [hoveredGroup, setHoveredGroup] = useState(-1);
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
  const idlePeak = useRef(activePeak);
  const hoverCapable = useRef(false);

  useEffect(() => {
    hoverCapable.current = window.matchMedia("(hover: hover)").matches;
  }, []);

  useEffect(() => {
    idlePeak.current = activePeak;
    if (!hovering.current && !focusInside.current) {
      peak.set(activePeak);
    }
  }, [activePeak, peak]);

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

  const moveToIdlePeak = useCallback(() => {
    peak.set(clamp(idlePeak.current, 0, lastTick));
  }, [lastTick, peak]);

  const pointAt = useCallback(
    (clientY: number) => {
      const nav = navRef.current;
      if (!nav) return;
      const ticks = Array.from(nav.querySelectorAll<HTMLElement>(".tick"));
      if (ticks.length === 0) return;
      const centers = ticks.map((tick) => {
        const rect = tick.getBoundingClientRect();
        return { y: rect.top + rect.height / 2, index: Number(tick.dataset.tick) };
      });
      if (clientY <= centers[0].y) {
        peak.set(centers[0].index);
        return;
      }
      for (let index = 1; index < centers.length; index += 1) {
        const before = centers[index - 1];
        const after = centers[index];
        if (clientY > after.y) continue;
        const portion = (clientY - before.y) / (after.y - before.y);
        peak.set(before.index + (after.index - before.index) * portion);
        return;
      }
      peak.set(centers.at(-1)!.index);
    },
    [peak]
  );

  const enterBars = (event: PointerEvent<HTMLElement>) => {
    if (!hoverCapable.current) return;
    hovering.current = true;
    setExpanded(true);
    pointAt(event.clientY);
  };

  const moveOnAppendix = (event: PointerEvent<HTMLElement>) => {
    if (!hovering.current) return;
    const link = document.elementFromPoint(event.clientX, event.clientY)
      ?.closest<HTMLElement>("[data-group]");
    setHoveredGroup(link ? Number(link.dataset.group) : -1);
    pointAt(event.clientY);
  };

  const leaveRegion = (event: PointerEvent<HTMLElement>) => {
    const next = event.relatedTarget;
    if (next instanceof Node && navRef.current?.contains(next)) return;
    if (!hovering.current) return;
    hovering.current = false;
    setHoveredGroup(-1);
    if (!focusInside.current) {
      setExpanded(false);
      moveToIdlePeak();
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
    moveToIdlePeak();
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
      onPointerMove={(event) => {
        if (event.target === event.currentTarget) return;
        moveOnAppendix(event);
      }}
      onFocus={focus}
      onBlur={blur}
      style={{
        "--t": progress,
        "--peak": peak,
        "--sg": String(stagger),
      } as unknown as MotionStyle}
      className="pointer-events-none fixed left-0 top-1/2 z-40 w-53.75 -translate-y-1/2 antialiased [font-synthesis:none] [--t:0] [--peak:0] [--min:0.3] [--col:56px] [--gap:8px] [@media(max-width:900px)]:hidden"
    >
      {/* 1. The collapsed trigger is strictly the bar column plus 10px.
             Once expanded, this separate region keeps visible labels hovered. */}
      <div
        data-hit
        onPointerEnter={enterBars}
        onPointerLeave={leaveRegion}
        className="pointer-events-auto absolute left-[-10px] -top-[10px] h-[calc(100%+20px)] w-[calc(var(--col)+20px)] in-data-[expanded=true]:pointer-events-none"
      />
      <div
        data-expanded-hit
        onPointerLeave={leaveRegion}
        className="pointer-events-none absolute -left-12 -top-8 h-[calc(100%+4rem)] w-[calc(100%+6rem)] in-data-[expanded=true]:pointer-events-auto"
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
            data-pointer-hovered={hoveredGroup === index ? "true" : undefined}
            style={{ "--i": index } as CSSVars}
          >
            <a
              href={`#${group.id}`}
              data-group={index}
              aria-current={index === activeIndex ? "location" : undefined}
              onClick={(event) => {
                if (!expanded) {
                  event.preventDefault();
                  return;
                }
                jump(event, index);
              }}
              className="pointer-events-none relative block"
            >
              <span
                aria-hidden="true"
                className="flex w-(--col) flex-col items-start gap-(--gap)"
              >
                {Array.from({ length: group.ticks }, (_, offset) => (
                  <i
                    key={offset}
                    className="tick"
                    data-tick={group.firstTick + offset}
                    style={{ "--n": group.firstTick + offset } as CSSVars}
                  />
                ))}
              </span>

              {/* Label: absolute overlay, centered on the group's first tick.
                     It never contributes to layout; --lt staggers the reveal. */}
              <span
                data-label
                className="pointer-events-none absolute top-0 left-[calc(var(--col)_+_8px)] flex h-px items-center [--lt:clamp(0,_calc(var(--t)_*_1.4_-_var(--i)_*_var(--sg)),_1)] opacity-(--lt) translate-x-[calc((1_-_var(--lt))_*_-8px)] motion-reduce:translate-x-0"
                style={{ "--n": group.firstTick } as CSSVars}
              >
                <span className="label-curve block max-w-[calc(215px_-_var(--col)_-_8px)] truncate whitespace-nowrap font-sans [font-size:var(--label-size)] leading-[23.8px] tracking-[-0.176px]">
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
