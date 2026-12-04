import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import { BookOpen02Icon } from "./icons";

export default function PageHeader({
  group,
  title,
  intro,
}: {
  group: string;
  title: string;
  intro?: string;
}) {
  return (
    <div className="pt-10 pb-7">
      <div className="items-center flex mb-[14.3px] min-h-[30px] gap-1.75 transition-colors duration-100">
        <BookOpen02Icon
          size={16}
          className="shrink-0 text-[#878684]"
        />
        <div className={cn("text-ellipsis whitespace-pre text-[#878684] hover:text-[#B3B2AF] transition-colors duration-100 line-clamp-1", typeClass("title"))}>
          {group}
        </div>
      </div>
      <h1 className="text-[32px] leading-[170%] tracking-[-0.32px] font-[550] text-[#EBEAE6]">
        {title}
      </h1>
      {intro && (
        <p className={cn("mt-[14.3px] max-w-[661.838px] text-[#878684]", typeClass("body"))}>
          {intro}
        </p>
      )}
    </div>
  );
}
