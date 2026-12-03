import { notFound } from "next/navigation";
import { SECTIONS, TOPICS } from "../../sections";

export function generateStaticParams() {
  return TOPICS.flatMap(({ topics }) =>
    topics.map(({ slug }) => ({ topic: slug }))
  );
}

export default async function TopicPage({
  params,
}: {
  params: Promise<{ topic: string }>;
}) {
  const { topic } = await params;
  const entry = TOPICS.flatMap((t) => t.topics).find(
    ({ slug }) => slug === topic
  );
  if (!entry) notFound();
  const { Component, title } = SECTIONS[entry.section];
  return (
    <article className="max-w-3xl p-10">
      <Component />
      <PrevNext slug={topic} />
    </article>
  );
}

function PrevNext({ slug }: { slug: string }) {
  const all = TOPICS.flatMap((t) => t.topics);
  const at = all.findIndex((t) => t.slug === slug);
  if (at === -1) return null;
  const prev = at > 0 ? all[at - 1] : null;
  const next = at < all.length - 1 ? all[at + 1] : null;
  return (
    <nav className="flex justify-between mt-16 pt-6 border-t border-neutral-200 text-sm">
      {prev ? (
        <a href={`/docs/${prev.slug}`} className="text-neutral-500 hover:text-neutral-900">
          ← {prev.section}
        </a>
      ) : (
        <span />
      )}
      {next ? (
        <a href={`/docs/${next.slug}`} className="text-neutral-500 hover:text-neutral-900">
          {next.section} →
        </a>
      ) : (
        <span />
      )}
    </nav>
  );
}
