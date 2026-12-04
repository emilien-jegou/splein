"use client";

import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import { ArrowLeft01Icon, ArrowRight01Icon } from "./icons";

type Item = { slug: string; section: string };

export default function PrevNext({
  prev,
  next,
}: {
  prev?: Item;
  next?: Item;
}) {
  return (
    <div className="flex justify-between mt-14 pt-5 gap-3 border-t border-t-solid border-t-[#28282A]">
      {prev ? (
        <a
          href={`/docs/${prev.slug}`}
          className="grid max-w-[48%] min-w-0 py-2.5 px-4 rounded-xl gap-1 [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-[#EBEAE60F]"
        >
          <div className="items-center flex gap-1">
            <ArrowLeft01Icon size={13} className="shrink-0 text-[#878684]" />
            <div className={cn("text-[#878684] font-[550]", typeClass("caption"))}>
              Previous
            </div>
          </div>
          <div className="items-center flex min-w-0 gap-1.75">
            <ArrowLeft01Icon size={16} className="shrink-0 text-[#878684]" />
            <div className={cn("text-ellipsis whitespace-pre text-[#EBEAE6] font-[550] line-clamp-1", typeClass("subtitle"))}>
              {prev.section}
            </div>
          </div>
        </a>
      ) : (
        <span />
      )}
      {next ? (
        <a
          href={`/docs/${next.slug}`}
          className="grid ml-auto max-w-[48%] min-w-0 text-right py-2.5 px-4 rounded-xl gap-1 [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-[#EBEAE60F]"
        >
          <div className="items-center flex justify-end gap-1">
            <div className={cn("text-right text-[#878684] font-[550]", typeClass("caption"))}>
              Next
            </div>
            <ArrowRight01Icon size={13} className="shrink-0 text-[#878684]" />
          </div>
          <div className="items-center flex justify-end min-w-0 gap-1.75">
            <div className={cn("text-right text-ellipsis whitespace-pre text-[#EBEAE6] font-[550] line-clamp-1", typeClass("subtitle"))}>
              {next.section}
            </div>
            <ArrowRight01Icon size={16} className="shrink-0 text-[#878684]" />
          </div>
        </a>
      ) : (
        <span />
      )}
    </div>
  );
}
