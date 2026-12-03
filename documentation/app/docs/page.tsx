import Link from "next/link";
import { SECTIONS, TOPICS } from "../sections";

export default function Docs() {
  return (
    <main className="max-w-3xl p-10">
      <h1 className="text-2xl font-semibold mb-6">Documentation</h1>
      <div className="space-y-8">
        {TOPICS.map(({ group, topics }) => (
          <div key={group}>
            <div className="text-sm font-semibold mb-2 text-neutral-500">{group}</div>
            <ul className="space-y-1">
              {topics.map(({ slug, section, blurb }) => (
                <li key={slug}>
                  <Link href={`/docs/${slug}`} className="text-neutral-700 hover:text-neutral-900">
                    {section}
                  </Link>
                  <span className="block text-xs text-neutral-400">{blurb}</span>
                </li>
              ))}
            </ul>
          </div>
        ))}
      </div>
    </main>
  );
}
