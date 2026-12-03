import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import type { ReactNode } from "react";
import CodeBlock from "../CodeBlock";

interface SectionShellProps {
  number: string;
  title: string;
  description: string;
  code?: string;
  children: ReactNode;
}

export default function SectionShell({
  number,
  title,
  description,
  code,
  children,
}: SectionShellProps) {
  return (
    <>
      <div className="flex flex-wrap items-baseline justify-between gap-x-8 gap-y-2">
        <div className={cn("font-semibold text-[#EBEAE6]", typeClass("display"))}>
          <span className={cn("font-mono text-[#57575A] mr-2", typeClass("caption"))}>
            {number}
          </span>
          {title}
        </div>
      </div>
      <p className="mt-2 text-[17px] leading-[155%] max-w-[661.838px] tracking-[-0.176px] text-[#878684]">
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
