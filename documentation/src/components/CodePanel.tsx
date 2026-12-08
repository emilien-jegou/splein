/** The code panel the design uses everywhere: one inset hairline on the dark
 *  card colour, content clipped to the rounded corners. Shared by MDX fenced
 *  blocks and the section shells so a snippet looks the same wherever it
 *  comes from. */
export default function CodePanel({
  children,
  className = "",
}: {
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <div
      data-comment-text
      className={`overflow-clip rounded-xl bg-[#131314] shadow-[#28282A_0px_0px_0px_1px_inset] ${className}`}
    >
      {children}
    </div>
  );
}
