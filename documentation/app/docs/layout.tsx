import Link from "next/link";
import { TOPICS } from "../sections";

export default function DocsLayout({
  children,
}: {
  children: React.ReactNode;
}) {
  return (
    <div className="min-h-screen bg-white flex">
      <aside className="w-64 shrink-0 border-r border-neutral-200 p-6 sticky top-0 h-screen overflow-y-auto">
        <Link href="/" className="block text-lg font-semibold mb-6">
          riode
        </Link>
        <nav className="space-y-6 text-sm">
          {TOPICS.map(({ group, topics }) => (
            <div key={group}>
              <div className="text-xs font-medium text-neutral-400 uppercase tracking-wide mb-2">
                {group}
              </div>
              <ul className="space-y-1.5">
                {topics.map(({ slug, section }) => (
                  <li key={slug}>
                    <Link
                      href={`/docs/${slug}`}
                      className="block text-neutral-600 hover:text-neutral-900"
                    >
                      {section}
                    </Link>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </nav>
      </aside>
      <main className="flex-1 min-w-0">{children}</main>
    </div>
  );
}
