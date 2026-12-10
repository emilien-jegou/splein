"use client";

// The docs navigation, composed from the Fluid Functionalism sidebar
// (https://www.fluidfunctionalism.com/docs/sidebar) rather than hand-rolled:
// the rail, offcanvas collapse, mobile drawer, keyboard shortcut, row
// gutters, traveling hover/active overlays and the scroll-fade viewport all
// come from the component. What is ours is the content — the wordmark, the
// search pill, the group/topic registry and the footer rows.

import { useEffect, useMemo, useRef, useState } from "react";
import { cn } from "@/lib/utils";
import { typeClass } from "@/lib/type-scale";
import {
  Sidebar as SidebarRoot,
  SidebarContent,
  SidebarFooter,
  SidebarGroup,
  SidebarGroupContent,
  SidebarGroupLabel,
  SidebarHeader,
  SidebarMenu,
  SidebarMenuButton,
  SidebarMenuItem,
} from "@/components/ui/sidebar";
import CommandPalette from "./CommandPalette";
import RiodeLogo from "./RiodeLogo";
import { SECTIONS, TOPICS } from "../sections";
import {
  BookOpen02Icon,
  ExternalLinkIcon,
  Layers01Icon,
  NotebookIcon,
  PackageIcon,
  RocketIcon,
  Search01Icon,
  SourceCodeIcon,
} from "./icons";

const SITE_SOURCE = "https://github.com/emilien-jegou/splein";

const GROUP_ICONS: Record<string, typeof NotebookIcon> = {
  "Get started": RocketIcon,
  Basics: BookOpen02Icon,
  API: NotebookIcon,
  Guide: BookOpen02Icon,
  Advanced: Layers01Icon,
  More: NotebookIcon,
  Reference: NotebookIcon,
  Toolkits: PackageIcon,
  Libraries: SourceCodeIcon,
};

// Collapsed groups outlive a client-side navigation: the island is re-created
// on every page (no transition:persist, so the active row is the server's),
// and this module-level set is what carries "you closed Basics" across.
const closedGroups = new Set<string>();

export default function Sidebar({ pathname }: { pathname: string }) {
  const [closed, setClosed] = useState<Set<string>>(() => new Set());
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [filter, setFilter] = useState("");
  const filterRef = useRef<HTMLInputElement>(null);

  const filteredTopics = useMemo(() => {
    const query = filter.trim().toLocaleLowerCase();
    return TOPICS.map((group) => ({
      ...group,
      topics: group.topics.filter(({ slug, section }) =>
        !query || `${SECTIONS[section]?.title ?? section} ${group.group} ${slug}`
          .toLocaleLowerCase()
          .includes(query)
      ),
    })).filter(({ topics }) => topics.length > 0);
  }, [filter]);

  // Adopt what the last page left collapsed only after hydration: the
  // prerendered markup always ships every group open, so reading the module
  // set during the first render would contradict it.
  useEffect(() => {
    if (closedGroups.size > 0) setClosed(new Set(closedGroups));
  }, []);

  useEffect(() => {
    const openSearch = () => setPaletteOpen(true);
    window.addEventListener("riode:open-search", openSearch);
    return () => window.removeEventListener("riode:open-search", openSearch);
  }, []);

  useEffect(() => {
    const focusFilter = (event: KeyboardEvent) => {
      if (event.key !== "/" || event.ctrlKey || event.metaKey || event.altKey) return;
      const target = event.target;
      if (target instanceof HTMLElement && (target.isContentEditable || /INPUT|TEXTAREA|SELECT/.test(target.tagName))) return;
      event.preventDefault();
      filterRef.current?.focus();
    };
    window.addEventListener("keydown", focusFilter);
    return () => window.removeEventListener("keydown", focusFilter);
  }, []);

  const setGroupOpen = (group: string, open: boolean) => {
    if (open) closedGroups.delete(group);
    else closedGroups.add(group);
    setClosed(new Set(closedGroups));
  };

  return (
    <SidebarRoot side="left" variant="sidebar" bordered={false} className="h-full">
      <SidebarHeader className="gap-3 pt-3.5 pr-2 pl-3.5">
        <a href="/" className="flex w-fit items-center gap-1.5 rounded-lg px-1.5 py-0.5 text-[20px] leading-[110%] font-bold text-white transition-colors duration-100 hover:bg-hover">
          <RiodeLogo />
        </a>
        <label className="flex h-[34px] w-full items-center gap-2 rounded-xl bg-hover pr-2 pl-2.5 text-center">
          <Search01Icon size={16} className="shrink-0 text-[#878684]" />
          <input
            ref={filterRef}
            aria-label="Filter navigation"
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
            placeholder="Filter"
            className={cn("min-w-0 grow bg-transparent text-left text-[#878684] outline-none placeholder:text-[#878684]", typeClass("body"))}
          />
          <span className="rounded-md px-1.5 py-px [box-shadow:#333335_0px_0px_0px_1px_inset]">
            <span className={cn("text-center font-mono text-[#878684]", typeClass("micro"))}>/</span>
          </span>
        </label>
      </SidebarHeader>
      <CommandPalette open={paletteOpen} onOpenChange={setPaletteOpen} />
      {/* No boundary hairlines and no top fade: the rail's only chrome at the
          scroll edge is the design's 28px bottom dissolve. The footer carries
          no rule either — the rows simply end. */}
      <SidebarContent
        divider={false}
        fade="end"
        className="pr-2 pl-3.5"
        viewportClassName="[--scroll-fade-size:28px]"
      >
        {filteredTopics.map(({ group, topics }) => {
          const Icon = GROUP_ICONS[group] ?? NotebookIcon;
          const open = filter.trim().length > 0 || !closed.has(group);
          return (
            <SidebarGroup
              key={group}
              collapsible
              open={open}
              onOpenChange={(next) => setGroupOpen(group, next)}
              className="mb-2 p-0"
            >
              <SidebarGroupLabel>
                <Icon size={16} className="shrink-0" />
                {group}
              </SidebarGroupLabel>
              <SidebarGroupContent>
                <SidebarMenu>
                  {topics.map(({ slug, section }) => {
                    const href = `/docs/${slug}`;
                    return (
                      <SidebarMenuItem key={slug}>
                        <SidebarMenuButton
                          size="sm"
                          className="h-8 text-sm"
                          isActive={pathname === href}
                          render={<a href={href} aria-current={pathname === href ? "page" : undefined} />}
                        >
                          {SECTIONS[section]?.title ?? section}
                        </SidebarMenuButton>
                      </SidebarMenuItem>
                    );
                  })}
                </SidebarMenu>
              </SidebarGroupContent>
            </SidebarGroup>
          );
        })}
        {/* Standalone rows below the groups, as the design has them. */}
        <SidebarMenu className="mb-2">
          <SidebarMenuItem>
            <SidebarMenuButton
              isActive={pathname === "/bench"}
              render={<a href="/bench" aria-current={pathname === "/bench" ? "page" : undefined} />}
            >
              Benchmarks
            </SidebarMenuButton>
          </SidebarMenuItem>
        </SidebarMenu>
      </SidebarContent>
      <SidebarFooter className="flex-row items-center gap-1 py-2 pr-2">
        <div className="flex h-7 items-center rounded-lg px-2">
          <div className={cn("font-mono text-[#878684]", typeClass("caption"))}>riode</div>
        </div>
        <a
          href={SITE_SOURCE}
          className="flex h-7 items-center gap-1 rounded-lg px-2 transition-colors duration-100 hover:bg-hover"
        >
          <div className={cn("font-mono text-[#878684]", typeClass("caption"))}>Site source</div>
          <ExternalLinkIcon size={12} className="shrink-0 text-[#57575A]" />
        </a>
      </SidebarFooter>
    </SidebarRoot>
  );
}
