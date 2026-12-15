"use client";

// The card's top bar floats above the reading surface without its own chrome.

import { useCallback, useEffect, useRef, useState } from "react";
import { AnimatePresence, animate, cubicBezier, motion, useReducedMotion } from "motion/react";
import { SidebarTrigger, useSidebar } from "@/components/ui/sidebar";
import { Tooltip } from "@/components/ui/tooltip";
import { cn } from "@/lib/utils";
import { useComments } from "./CommentProvider";
import CommentCopyMenu from "./CommentCopyMenu";
import { Search01Icon } from "./icons";
import RiodeLogo from "./RiodeLogo";

const TRIGGER_CLASS = "shrink-0 rounded-lg [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover";

// Paper's blue-400 / blue-600, spelled as sRGB so Motion can interpolate
// them; oklch() strings are not animatable.
const BLUE_ICON = "#50a2ff";
const BLUE_SURFACE = "rgba(22, 93, 252, 0.05)";
const BLUE_SURFACE_HOVER = "rgba(22, 93, 252, 0.1)";
const BLUE_RING = "inset 0 0 0 1px rgba(80, 162, 255, 0.4)";
const MUTED_ICON = "#878684";
const MUTED_RING = "inset 0 0 0 1px #333335";
const HOVER_SURFACE = "rgba(235, 234, 230, 0.059)";
const CLEAR = "rgba(0, 0, 0, 0)";
const OUT = cubicBezier(0.23, 1, 0.32, 1);
const COLORS = { duration: 0.24, ease: OUT };

export default function TopBar({ pathname }: { pathname: string }) {
  const { comments } = useComments();
  const count = comments.length;
  const active = count > 0;
  const reduceMotion = useReducedMotion();
  const { open, isMobile } = useSidebar();
  // The open sidebar is its own panel; its collapse control belongs to the
  // reading card, not inside the panel. Collapsed (or on the mobile drawer)
  // there is no panel to be outside of, so it returns beside the wordmark.
  const triggerInCard = open && !isMobile;
  const buttonRef = useRef<HTMLButtonElement>(null);
  const shimmerRef = useRef<HTMLSpanElement>(null);
  const previousCount = useRef<number | null>(null);
  const [notice, setNotice] = useState<{ id: number; text: string } | null>(null);
  const noticeTimer = useRef<number | null>(null);
  const announceCopy = useCallback((copied: number) => {
    setNotice({
      id: Date.now(),
      text: `Copied ${copied} comment${copied === 1 ? "" : "s"}`,
    });
    if (noticeTimer.current) window.clearTimeout(noticeTimer.current);
    noticeTimer.current = window.setTimeout(() => setNotice(null), 1800);
  }, []);
  useEffect(() => () => {
    if (noticeTimer.current) window.clearTimeout(noticeTimer.current);
  }, []);
  // A count change is a pulse, not a bounce: the button scales up a hair while
  // its surface lightens. The first mount stays quiet so loading a page with
  // comments does not animate before the badge has anything to say.
  useEffect(() => {
    if (previousCount.current === null) {
      previousCount.current = count;
      return;
    }
    if (previousCount.current === count) return;
    previousCount.current = count;
    if (reduceMotion) return;
    const pulse = { duration: 0.45, ease: OUT };
    if (buttonRef.current) {
      void animate(buttonRef.current, { scale: [1, 1.06, 1] }, pulse);
    }
    if (shimmerRef.current) {
      void animate(shimmerRef.current, { opacity: [0, 0.14, 0] }, pulse);
    }
  }, [count, reduceMotion]);

  return (
    <div className="contents">
      <div className="fixed left-3.5 top-[14px] z-[76] flex items-center gap-2">
        <a href="/" aria-label="Riode home" className="shrink-0 rounded-[10px] px-1.5 py-0.5">
          <RiodeLogo />
        </a>
        <div className={cn(triggerInCard && "fixed left-[calc(var(--sidebar-width)+0.875rem)] top-[14px]")}>
          <SidebarTrigger size="icon-compact" className={TRIGGER_CLASS} />
        </div>
      </div>
      <div
        className="sticky top-0 z-[75] mx-px mt-px flex min-h-12 items-center justify-end gap-2 px-3.5 py-2.5"
      >
        <div className="flex w-[256px] shrink-0 items-center justify-end gap-3 text-xs/4">
          <Tooltip content="Search documentation" shortcut="⌘K">
          <button type="button" onClick={() => window.dispatchEvent(new Event("riode:open-search"))} className="flex h-7 items-center gap-1.5 rounded-[10px] pl-1.5 pr-1 [box-shadow:#333335_0px_0px_0px_1px_inset] hover:bg-hover" aria-label="Search documentation">
            <Search01Icon size={16} className="shrink-0 text-[#878684]" />
            <span className="shrink-0 text-[14px] leading-none tracking-[-0.176px] text-[#878684]">Search</span>
            <kbd className="flex items-center gap-px rounded-md bg-[#EBEAE608] px-1.5 py-1 [box-shadow:#333335_0px_0px_0px_1px_inset]">
              <svg xmlns="http://www.w3.org/2000/svg" width="12" height="12" viewBox="0 0 9 9" aria-hidden="true" className="shrink-0">
                <path d="M5.625 3.375v2.249H3.375V3.375z m0 2.249h1.125a1.125 1.125 90 1 1-1.125 1.126z m-2.25 0.001H2.25a1.125 1.125 90 1 0 1.125 1.126zM5.625 3.375V2.25a1.125 1.125 90 1 1 1.125 1.125zM3.375 3.375V2.25a1.125 1.125 90 1 0-1.125 1.125z" fill="none" stroke="#878684" strokeWidth="0.8" strokeLinejoin="round" />
              </svg>
              <span className="inline-block h-fit text-center font-sans text-[12px] leading-none tracking-[-0.16px] text-[#878684]">K</span>
            </kbd>
          </button>
          </Tooltip>
          <CommentCopyMenu comments={comments} pathname={pathname} onCopied={announceCopy}>
            <Tooltip content={active ? "Open comments" : "Comments"}>
            <motion.button
              ref={buttonRef}
              type="button"
              data-open-comments
              onClick={(event) => window.dispatchEvent(new CustomEvent("riode:open-comments", { detail: event.currentTarget }))}
              className="relative grid size-7 place-items-center rounded-[10px]"
              initial={false}
              animate={{
                color: active ? BLUE_ICON : MUTED_ICON,
                backgroundColor: active ? BLUE_SURFACE : CLEAR,
                boxShadow: active ? BLUE_RING : MUTED_RING,
              }}
              whileHover={{
                backgroundColor: active ? BLUE_SURFACE_HOVER : HOVER_SURFACE,
              }}
              transition={reduceMotion ? { duration: 0 } : COLORS}
              aria-label={active ? `Open comments (${count})` : "Open comments"}
            >
              <span
                ref={shimmerRef}
                aria-hidden="true"
                className="pointer-events-none absolute inset-0 rounded-[10px] bg-white opacity-0"
              />
              <span className="relative grid size-full place-items-center">
                <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
                  <path d="M21.96 12.5c0 4.7-3.5 8.5-9.96 8.5-1.6 0-3.1-.2-4.5-.7L3.7 22l.5-3.9A9 9 0 0 1 2 12.5C2 7.8 5.6 4 12 4s9.96 3.8 9.96 8.5Z" />
                  <path d="M8.75 14.5h6.5M8.75 9.5h3.5" />
                </svg>
                {count > 0 && (
                  <span
                    aria-hidden="true"
                    className="pointer-events-none absolute -right-1 -top-1 grid h-3 min-w-3 place-items-center rounded-full bg-[oklch(54.6%_0.245_262.9)] px-[3px] font-mono text-[10px] leading-none font-medium text-white"
                  >
                    {count}
                  </span>
                )}
              </span>
            </motion.button>
            </Tooltip>
          </CommentCopyMenu>
          <AnimatePresence>
            {notice && (
              <motion.span
                key={notice.id}
                role="status"
                initial={{ opacity: 0, y: reduceMotion ? 0 : -4 }}
                animate={{ opacity: 1, y: 0 }}
                exit={{ opacity: 0, y: reduceMotion ? 0 : -4 }}
                transition={{ duration: reduceMotion ? 0 : 0.16 }}
                className="pointer-events-none absolute right-3.5 top-full mt-1 whitespace-nowrap rounded-md border border-[#28282A] bg-[#131314] px-2 py-1 text-[11px] leading-none text-[#EBEAE6] shadow-lg"
              >
                {notice.text}
              </motion.span>
            )}
          </AnimatePresence>
        </div>
      </div>
    </div>
  );
}
