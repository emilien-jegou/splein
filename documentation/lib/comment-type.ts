// Responsibility: Defines comment types and their shared labels and visual treatments.

import { Schema } from "effect";

export const COMMENT_TYPES = ["none", "issue", "question", "note", "feature-request"] as const;
export const CommentTypeSchema = Schema.Literals(COMMENT_TYPES);
export type CommentType = Schema.Schema.Type<typeof CommentTypeSchema>;

export const COMMENT_TYPE_PRESENTATION = {
  none: {
    label: null,
    color: "#858585",
    trigger: "border border-dashed border-[#777] text-[#929292]",
    badge: "",
    marker: "border-dashed border-[#777] bg-[#777]/5 text-[#929292] hover:bg-[#777]/10",
  },
  issue: {
    label: "Issue",
    color: "#fb7185",
    trigger: "border border-red-400/20 bg-red-400/10 text-red-300",
    badge: "bg-red-400/10 text-red-300",
    marker: "border-red-400/20 bg-red-400/10 text-red-300 hover:bg-red-400/20",
  },
  question: {
    label: "Question",
    color: "#60a5fa",
    trigger: "border border-blue-400/20 bg-blue-400/10 text-blue-300",
    badge: "bg-blue-400/10 text-blue-300",
    marker: "border-blue-400/20 bg-blue-400/10 text-blue-300 hover:bg-blue-400/20",
  },
  note: {
    label: "Note",
    color: "#60a5fa",
    trigger: "border border-blue-400/20 bg-blue-400/10 text-blue-300",
    badge: "bg-blue-400/10 text-blue-300",
    marker: "border-blue-400/20 bg-blue-400/10 text-blue-300 hover:bg-blue-400/20",
  },
  "feature-request": {
    label: "Feature request",
    color: "#facc15",
    trigger: "border border-yellow-400/20 bg-yellow-400/10 text-yellow-300",
    badge: "bg-yellow-400/10 text-yellow-300",
    marker: "border-yellow-400/20 bg-yellow-400/10 text-yellow-300 hover:bg-yellow-400/20",
  },
} satisfies Record<CommentType, {
  label: string | null;
  color: string;
  trigger: string;
  badge: string;
  marker: string;
}>;
