// Build-time search index: one prerendered JSON endpoint. Collected from the
// section registry (page rows) and the raw MDX sources (`##`/`###` heading
// rows, slugified to match the DOM ids rehype-slug generates, which is
// github-slugger's algorithm).
import { SECTIONS, TOPICS } from "../sections";
import { CONTENT } from "../content-map";

const sources = import.meta.glob("../components/sections/**/*.mdx", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

/**
 * github-slugger's algorithm (what rehype-slug uses to write the ids): keep
 * letters, digits, marks, underscores, hyphens and spaces, then turn spaces
 * into hyphens. A repeated heading gets a numeric suffix, so one slugger is
 * created per page.
 */
function createSlugger(): (text: string) => string {
  const seen = new Map<string, number>();
  return (text: string) => {
    const base = text
      .trim()
      .toLowerCase()
      .replace(/[^\p{L}\p{N}\p{M}\p{Pc}\- ]/gu, "")
      .replace(/ /g, "-");
    const count = seen.get(base) ?? 0;
    seen.set(base, count + 1);
    return count === 0 ? base : `${base}-${count}`;
  };
}

export interface IndexItem {
  value: string;
  label: string;
  group?: string;
  description?: string;
  keywords?: readonly string[];
}

export const GET = () => {
  const items: IndexItem[] = [];
  for (const group of TOPICS) {
    for (const entry of group.topics) {
      const title = SECTIONS[entry.section]?.title ?? entry.section;
      items.push({
        value: `/docs/${entry.slug}`,
        label: title,
        group: group.group,
        description: entry.blurb,
        keywords: [entry.section, entry.slug],
      });
      const file = CONTENT[entry.slug]?.split("/").pop();
      const src = Object.entries(sources).find(
        ([k]) => k.split("/").pop() === file
      )?.[1];
      if (!src) continue;
      const slugify = createSlugger();
      for (const m of src.matchAll(/^#{2,3}\s+(.+?)\s*$/gm)) {
        const text = m[1].replace(/[*`]/g, "").trim();
        items.push({
          value: `/docs/${entry.slug}#${slugify(text)}`,
          label: text,
          group: title,
        });
      }
    }
  }
  // Pages that are not docs topics (the sidebar links them directly).
  items.push({
    value: "/bench",
    label: "Benchmark history",
    group: "Benchmarks",
    description: "Build and live-edit times, next to plain cargo.",
    keywords: ["bench", "benchmarks", "performance", "timings"],
  });
  return new Response(JSON.stringify({ items }), {
    headers: { "Content-Type": "application/json" },
  });
};
