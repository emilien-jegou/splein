import Link from "next/link";
import { TOPICS } from "./sections";

export default function Home() {
  return (
    <main className="min-h-screen bg-white p-16 max-w-5xl mx-auto">
      <h1 className="text-4xl font-semibold mb-3">riode</h1>
      <p className="text-lg text-neutral-500 mb-12 max-w-2xl">
        A retained-tree UI engine: its own layout solver, its own renderer, no DOM
        and no cascade. Screens are Rust; the tags look like JSX and the props
        look like Tailwind.
      </p>
      <div className="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-4">
        {TOPICS.map(({ group, topics }) => (
          <div key={group} className="border border-neutral-200 rounded-xl p-5">
            <div className="text-sm font-semibold mb-3">{group}</div>
            <ul className="space-y-2">
              {topics.map(({ slug, section, blurb }) => (
                <li key={slug}>
                  <Link
                    href={`/docs/${slug}`}
                    className="block text-sm text-neutral-600 hover:text-neutral-900"
                  >
                    <span className="font-medium">{section}</span>
                    <span className="block text-xs text-neutral-400">{blurb}</span>
                  </Link>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </main>
  );
}
