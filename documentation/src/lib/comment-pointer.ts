// Responsibility: Shares the latest pointer position with section-comment visibility checks.

export type PointerPoint = { x: number; y: number };

let pointerPoint: PointerPoint | null = null;

export function rememberPointerPoint(point: PointerPoint) {
  pointerPoint = point;
}

export function lastPointerPoint() {
  return pointerPoint;
}
