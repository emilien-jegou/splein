// Responsibility: Shows section comment actions only near a section's start.

import { useEffect, useState } from "react";
import { lastPointerPoint } from "../lib/comment-pointer";

const START_RADIUS = 100;

function isNearStart(reference: Element | null, point: { x: number; y: number } | null) {
  if (!reference || !point) return false;
  const bounds = reference.getBoundingClientRect();
  return Math.hypot(point.x - bounds.left, point.y - bounds.top) <= START_RADIUS;
}

export function useSectionCommentVisibility(reference: Element | null, enabled = true) {
  const [nearStart, setNearStart] = useState(() =>
    enabled && isNearStart(reference, lastPointerPoint())
  );

  useEffect(() => {
    if (!enabled || !reference) {
      setNearStart(false);
      return;
    }

    const update = (event: PointerEvent) => {
      const commandMenuOpen = document.querySelector('[data-slot="command-menu"]');
      setNearStart(
        !commandMenuOpen
        && isNearStart(reference, { x: event.clientX, y: event.clientY })
      );
    };
    const recheck = () => {
      const point = lastPointerPoint();
      setNearStart(
        !document.querySelector('[data-slot="command-menu"]')
        && isNearStart(reference, point)
      );
    };

    recheck();
    document.addEventListener("pointermove", update);
    document.addEventListener("scroll", recheck, true);
    window.addEventListener("resize", recheck);
    return () => {
      document.removeEventListener("pointermove", update);
      document.removeEventListener("scroll", recheck, true);
      window.removeEventListener("resize", recheck);
    };
  }, [enabled, reference]);

  return nearStart;
}
