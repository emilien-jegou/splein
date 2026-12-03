import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import type { ReactNode } from "react";
import CodeBlock from "../CodeBlock";

interface SectionShellProps {
  description: string;
  code?: string;
  children: ReactNode;
}

export default function SectionShell({
  description,
  code,
  children,
}: SectionShellProps) {
  return (
    <>
      <p className="mt-1 text-[17px] leading-[155%] max-w-[661.838px] tracking-[-0.176px] text-[#878684]">
        {description}
      </p>
      {code && (
        <div className="mt-6 rounded-xl overflow-clip shadow-[#28282A_0px_0px_0px_1px_inset] bg-[#131314]">
          <CodeBlock code={code} />
        </div>
      )}
      {children && (
        <div className="prose-riode typeset mt-8">{children}</div>
      )}
    </>
  );
}
