"use client";

// The docs navigation, composed from the Fluid Functionalism sidebar
// (https://www.fluidfunctionalism.com/docs/sidebar) rather than hand-rolled:
// the rail, offcanvas collapse, mobile drawer, keyboard shortcut, row
// gutters, traveling hover/active overlays and the scroll-fade viewport all
// come from the component. What is ours is the content — the wordmark, the
// search pill, the group/topic registry and the footer rows.

import { useEffect, useState } from "react";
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

  // Adopt what the last page left collapsed only after hydration: the
  // prerendered markup always ships every group open, so reading the module
  // set during the first render would contradict it.
  useEffect(() => {
    if (closedGroups.size > 0) setClosed(new Set(closedGroups));
  }, []);

  const setGroupOpen = (group: string, open: boolean) => {
    if (open) closedGroups.delete(group);
    else closedGroups.add(group);
    setClosed(new Set(closedGroups));
  };

  return (
    <SidebarRoot side="left" variant="sidebar" bordered={false} className="h-full">
      <SidebarHeader className="gap-3 pt-3.5 pr-2 pl-3.5">
        <a
          href="/"
          className="w-fit rounded-lg px-1.5 py-0.5 text-[16px] leading-[160%] font-semibold tracking-[-0.176px] text-[#EBEAE6] transition-colors duration-100 hover:bg-hover"
        >
          riode
        </a>
        <button
          type="button"
          onClick={() => setPaletteOpen(true)}
          className="flex h-[34px] w-full items-center gap-2 rounded-[999px] bg-hover pr-2 pl-2.5 text-center transition-colors duration-100 hover:[box-shadow:#333335_0px_0px_0px_1px_inset]"
        >
          <Search01Icon size={16} className="shrink-0 text-[#878684]" />
          <span className={cn("min-w-0 grow basis-[0%] text-left text-[#878684]", typeClass("body"))}>
            Search
          </span>
          <span className="rounded-md px-1.5 py-px [box-shadow:#333335_0px_0px_0px_1px_inset]">
            <span className={cn("text-center font-mono text-[#878684]", typeClass("micro"))}>Ctrl K</span>
          </span>
        </button>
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
        {TOPICS.map(({ group, topics }) => {
          const Icon = GROUP_ICONS[group] ?? NotebookIcon;
          const open = !closed.has(group);
          return (
            <SidebarGroup
              key={group}
              collapsible
              open={open}
              onOpenChange={(next) => setGroupOpen(group, next)}
              className="mb-2.5 p-0"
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
