// @ts-check
import { defineConfig } from "astro/config";
import react from "@astrojs/react";
import mdx from "@astrojs/mdx";
import tailwindcss from "@tailwindcss/vite";
import remarkGfm from "remark-gfm";
import { rehypeCodePanel } from "./mdx/rehype-code-panel.ts";

export default defineConfig({
  site: "https://riode.dev",
  integrations: [react(), mdx()],
  vite: {
    plugins: [tailwindcss()],
  },
  markdown: {
    remarkPlugins: [remarkGfm],
    // Fenced blocks are rewritten into the design's code panel at build time:
    // Astro hands a mapped `pre` component a slot, not the source, so the
    // component map cannot do it.
    rehypePlugins: [rehypeCodePanel],
    syntaxHighlight: false,
  },
});
