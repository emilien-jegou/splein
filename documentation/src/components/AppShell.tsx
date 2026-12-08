"use client";

// The documentation chrome as one island: the Fluid Functionalism provider
// owns the layout (rail + collapsing column on the left, the scrolling card
// on the right), and the page body arrives from the .astro page as children.
// Everything shares one React tree, which is what lets the top bar's trigger
// and the sidebar's rail drive the same state.

import { useEffect, useRef, type ReactNode } from "react";
import { IconProvider } from "@/lib/icon-context";
import { SidebarInset, SidebarProvider, useSidebar } from "@/components/ui/sidebar";
import DocsSidebar from "./Sidebar";
import TopBar from "./TopBar";
import Comments from "./Comments";
import DatabaseProvider from "./DatabaseProvider";
import CommentProvider from "./CommentProvider";
import { ChevronRightIcon, PanelLeftIcon } from "./icons";

// The vendored parts look up their glyphs by role name; hand them the set the
// rest of the site draws, so the trigger and the group chevrons match.
const SHELL_ICONS = {
  "panel-left": PanelLeftIcon,
  "chevron-right": ChevronRightIcon,
};

// A static build has no server to hand the open state back, so it lives in
// module scope: the island is re-created on every client-side navigation, and
// this is what keeps "you collapsed it" true across the trip.
let sidebarOpen = true;

/** Mirrors the provider's open state into module scope, and re-applies the
 *  remembered value after hydration. Doing the restore during the first render
 *  instead would contradict the prerendered markup, which always ships the
 *  expanded sidebar.
 *
 *  The provider is left UNCONTROLLED on purpose: it writes to `onOpenChange`
 *  when that prop is passed and to its own state otherwise, so handing it a
 *  callback without an `open` prop freezes the sidebar open forever. Reading
 *  the state from inside the provider and writing it out is the controlled-free
 *  way to persist it. */
function SidebarOpenSync() {
  const { open, setOpen } = useSidebar();
  const restored = useRef(false);
  useEffect(() => {
    if (!restored.current) {
      restored.current = true;
      if (open !== sidebarOpen) {
        setOpen(sidebarOpen);
        return;
      }
    }
    sidebarOpen = open;
  }, [open, setOpen]);
  return null;
}

export default function AppShell({
  pathname,
  children,
}: {
  pathname: string;
  children: ReactNode;
}) {
  return (
    <DatabaseProvider>
      <CommentProvider>
        <IconProvider icons={SHELL_ICONS}>
          <SidebarProvider
            width="268px"
            defaultOpen
            persist={false}
            peek="hover"
            className="h-full min-h-0 pt-1.5 pr-3.5 pb-3.5"
          >
            <SidebarOpenSync />
            <DocsSidebar pathname={pathname} />
            {/* The card is the scroll root: the top bar sticks to its top edge and
                the article scrolls underneath it, instead of the document growing
                and dragging the rounded card's edges off-screen. */}
            <SidebarInset
              data-scroll-root
              className="min-w-0 flex-1 overflow-y-auto overscroll-contain rounded-2xl [box-shadow:#333335_0px_0px_0px_1px_inset]"
            >
              <TopBar />
              {children}
            </SidebarInset>
            <Comments pathname={pathname} />
          </SidebarProvider>
        </IconProvider>
      </CommentProvider>
    </DatabaseProvider>
  );
}
