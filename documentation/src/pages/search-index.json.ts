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

/** Matches github-slugger for plain-ASCII headings. */
function slugify(text: string): string {
  return text
    .toLowerCase()
    .replace(/[^\w\- ]/g, "")
    .trim()
    .replace(/ /g, "-");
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
      for (const m of src.matchAll(/^#{2,3}\s+(.+?)\s*$/gm)) {
        const text = m[1].replace(/[*`_]/g, "").trim();
        items.push({
          value: `/docs/${entry.slug}#${slugify(text)}`,
          label: text,
          group: title,
        });
      }
    }
  }
  return new Response(JSON.stringify({ items }), {
    headers: { "Content-Type": "application/json" },
  });
};
