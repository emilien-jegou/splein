import { useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { SizeProvider, useSize } from "@/lib/size-context";
import { SECTIONS, TOPICS } from "../sections";
import {
  ArrowDown01Icon,
  BookOpen02Icon,
  Layers01Icon,
  NotebookIcon,
  PackageIcon,
  RocketIcon,
  Search01Icon,
  SourceCodeIcon,
  ExternalLinkIcon,
} from "./icons";

const GROUP_ICONS: Record<string, typeof NotebookIcon> = {
  "Get started": RocketIcon,
  Basics: BookOpen02Icon,
  Advanced: Layers01Icon,
  Reference: NotebookIcon,
  Toolkits: PackageIcon,
  Libraries: SourceCodeIcon,
};

const ALL_TOPICS = TOPICS.flatMap(({ group, topics }) =>
  topics.map(({ slug, section, blurb }) => ({
    group,
    slug,
    section,
    blurb,
    title: SECTIONS[section]?.title ?? section,
  }))
);

type Topic = (typeof ALL_TOPICS)[number];

export default function Sidebar({ pathname }: { pathname: string }) {
  return (
    <SizeProvider size="compact">
      <SidebarContent pathname={pathname} />
    </SizeProvider>
  );
}

function SidebarContent({ pathname }: { pathname: string }) {
  const { type } = useSize();
  const [closed, setClosed] = useState<Set<string>>(new Set());
  const [query, setQuery] = useState("");
  const [searchOpen, setSearchOpen] = useState(false);
  const [active, setActive] = useState(0);
  const inputRef = useRef<HTMLInputElement>(null);
  const blurTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        inputRef.current?.focus();
        inputRef.current?.select();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const results = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return [];
    return ALL_TOPICS.filter(
      (t) =>
        t.title.toLowerCase().includes(q) ||
        t.blurb.toLowerCase().includes(q) ||
        t.group.toLowerCase().includes(q)
    ).slice(0, 8);
  }, [query]);

  useEffect(() => setActive(0), [query]);

  const closeSearch = () => {
    setSearchOpen(false);
    setQuery("");
  };

  const onSearchKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      closeSearch();
      inputRef.current?.blur();
    } else if (e.key === "ArrowDown") {
      e.preventDefault();
      setActive((i) => Math.min(i + 1, results.length - 1));
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      setActive((i) => Math.max(i - 1, 0));
    } else if (e.key === "Enter" && results[active]) {
      window.location.assign(`/docs/${results[active].slug}`);
      closeSearch();
      inputRef.current?.blur();
    }
  };

  const toggle = (group: string) => {
    setClosed((prev) => {
      const next = new Set(prev);
      if (next.has(group)) next.delete(group);
      else next.add(group);
      return next;
    });
  };

  const resultActive = (i: number) =>
    i === active
      ? "bg-[#EBEAE60F]"
      : "hover:bg-[#EBEAE60F]";

  return (
    <>
      <div className="items-center flex justify-between mb-3 mr-2 gap-2">
        <a
          href="/"
          className="py-0.5 px-1.5 rounded-lg text-[16px] font-semibold tracking-[-0.176px] leading-[160%] text-[#EBEAE6] transition-colors duration-100 ease-[var(--ease-out)] hover:bg-[#EBEAE60F]"
        >
          riode
        </a>
      </div>
      <div className="relative shrink-0 mb-2.5 mr-2">
        <div className="items-center h-[34px] flex text-center pr-2 pl-2.5 rounded-[999px] gap-2 bg-[#EBEAE60F] focus-within:[box-shadow:#333335_0px_0px_0px_1px_inset]">
          <Search01Icon size={16} className="shrink-0 text-[#878684]" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              setQuery(e.target.value);
              setSearchOpen(true);
            }}
            onFocus={() => {
              clearTimeout(blurTimer.current);
              setSearchOpen(true);
            }}
            onBlur={() => {
              blurTimer.current = setTimeout(() => setSearchOpen(false), 120);
            }}
            onKeyDown={onSearchKeyDown}
            placeholder="Search"
            className={cn("basis-[0%] grow min-w-0 text-left text-[#EBEAE6] placeholder:text-[#878684] bg-transparent outline-none", type.body)}
          />
          <div className="py-px px-1.5 rounded-md [box-shadow:#333335_0px_0px_0px_1px_inset]">
            <div className={cn("text-center text-[#878684]", type.micro)}>
              Ctrl K
            </div>
          </div>
        </div>
        {searchOpen && query.trim() && (
          <div
            className="search-pop absolute z-20 top-[38px] left-0 right-0 rounded-xl bg-[#131314] shadow-[#333335_0px_0px_0px_1px_inset] overflow-hidden py-1"
          >
            {results.length === 0 ? (
              <div className={cn("px-3 py-2 text-[#57575A]", type.caption)}>
                No results
              </div>
            ) : (
              results.map((t: Topic, i: number) => (
                <a
                  key={t.slug}
                  href={`/docs/${t.slug}`}
                  onMouseDown={(e) => e.preventDefault()}
                  onClick={() => {
                    closeSearch();
                    inputRef.current?.blur();
                  }}
                  onMouseEnter={() => setActive(i)}
                  className={`flex items-baseline h-8 px-2.5 rounded-lg gap-2.25 ${resultActive(i)}`}
                >
                  <span className={cn("min-w-0 text-ellipsis whitespace-pre text-[#B3B2AF] line-clamp-1", type.subtitle)}>
                    {t.title}
                  </span>
                  <span className={cn("text-[#57575A] line-clamp-1", type.caption)}>
                    {t.group}
                  </span>
                </a>
              ))
            )}
          </div>
        )}
      </div>
      <nav className="basis-[0%] grow min-h-0 pr-2 overflow-y-auto overscroll-contain [mask-image:linear-gradient(rgb(0,0,0)_calc(100%-28px),rgba(0,0,0,0))] [overscroll-behavior:contain]">
        <div className="pb-7">
          {TOPICS.map(({ group, topics }, gi) => {
            const Icon = GROUP_ICONS[group] ?? NotebookIcon;
            const open = !closed.has(group);
            return (
              <div key={group} className={gi === 0 ? "" : "mt-2.5"}>
                <button
                  type="button"
                  onClick={() => toggle(group)}
                  aria-expanded={open}
                  className="items-center h-[30px] flex w-full px-2 rounded-lg gap-2 text-left transition-colors duration-100 hover:bg-[#EBEAE60F]"
                >
                  <Icon size={16} className="shrink-0 text-[#878684]" />
                  <div className={cn("basis-[0%] grow font-medium text-[#878684]", type.caption)}>
                    {group}
                  </div>
                  <ArrowDown01Icon
                    size={12}
                    className={`shrink-0 text-[#878684] transition-transform duration-150 ease-[var(--ease-out)] ${
                      open ? "" : "-rotate-90"
                    }`}
                  />
                </button>
                <div className="collapse-grid" data-open={open} aria-hidden={!open} inert={!open}>
                  <div>
                    <ul>
                      {topics.map(({ slug, section }) => {
                        const href = `/docs/${slug}`;
                        const itemActive = pathname === href;
                        const label = SECTIONS[section]?.title ?? section;
                        return (
                          <li key={slug}>
                            <a
                              href={href}
                              className={
                                itemActive
                                  ? "items-center h-8 flex relative z-1 pr-7.5 pl-2.5 rounded-lg gap-2.25 bg-[#EBEAE60F]"
                                  : "items-center h-8 flex relative z-1 pr-7.5 pl-2.5 rounded-lg gap-2.25 transition-colors duration-100 hover:bg-[#EBEAE60F]"
                              }
                            >
                              <span
                                className={
                                  itemActive
                                    ? cn("min-w-0 text-ellipsis whitespace-pre font-medium text-[#EBEAE6] line-clamp-1", type.subtitle)
                                    : cn("min-w-0 text-ellipsis whitespace-pre text-[#B3B2AF] line-clamp-1", type.subtitle)
                                }
                              >
                                {label}
                              </span>
                            </a>
                          </li>
                        );
                      })}
                    </ul>
                  </div>
                </div>
              </div>
            );
          })}
        </div>
      </nav>
      <div className="items-center flex shrink-0 pr-2 gap-1 py-2 border-t border-t-solid border-t-[#28282A]">
        <div className="items-center h-7 flex px-2 rounded-lg">
          <div className={cn("font-mono text-[#878684]", type.caption)}>
            riode
          </div>
        </div>
        <a
          href="https://github.com/riode"
          className="items-center h-7 flex px-2 rounded-lg gap-1 transition-colors duration-100 hover:bg-[#EBEAE60F]"
        >
          <div className={cn("font-mono text-[#878684]", type.caption)}>
            Site source
          </div>
          <ExternalLinkIcon size={12} className="shrink-0 text-[#57575A]" />
        </a>
      </div>
    </>
  );
}
