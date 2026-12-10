// Responsibility: Decides when a rightward comment swipe commits deletion.

export type CommentSwipe = {
  horizontalDistance: number;
  horizontalVelocity: number;
};

export function shouldDeleteComment({ horizontalDistance, horizontalVelocity }: CommentSwipe) {
  return horizontalDistance >= 96 || horizontalVelocity >= 700;
}
