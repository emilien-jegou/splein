import { SECTIONS } from "../sections";

export default function Libs() {
  return (
    <main className="max-w-3xl p-10">
      {(() => { const C = SECTIONS["libs-index"].Component; return <C />; })()}
    </main>
  );
}
