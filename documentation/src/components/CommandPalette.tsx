"use client";

import { useEffect, useRef, useState } from "react";
import {
  CommandMenu,
  CommandMenuDialog,
  CommandMenuEmpty,
  CommandMenuFooter,
  CommandMenuInput,
  CommandMenuList,
  type CommandMenuItemData,
} from "@/components/ui/command-menu";

/**
 * The docs search palette. Mount once (in the Sidebar); the dialog binds
 * mod+k itself. The index is the prerendered /search-index.json, fetched
 * lazily the first time the palette opens, so page loads pay nothing.
 */
export default function CommandPalette({
  open,
  onOpenChange,
}: {
  open: boolean;
  onOpenChange: (open: boolean) => void;
}) {
  const [items, setItems] = useState<CommandMenuItemData[]>([]);
  const loaded = useRef(false);

  useEffect(() => {
    if (!open || loaded.current) return;
    loaded.current = true;
    fetch("/search-index.json")
      .then((r) => r.json())
      .then((data: { items: CommandMenuItemData[] }) => setItems(data.items))
      .catch(() => {
        loaded.current = false;
      });
  }, [open]);

  return (
    <CommandMenuDialog
      open={open}
      onOpenChange={onOpenChange}
      title="Search the docs"
      description="Search pages and headings."
    >
      <CommandMenu
        items={items}
        onSelect={(item) => {
          window.location.assign(item.value);
          onOpenChange(false);
        }}
      >
        <CommandMenuInput placeholder="Search the docs…" />
        <CommandMenuList className="max-h-[min(360px,60dvh)]">
          <CommandMenuEmpty>No results</CommandMenuEmpty>
        </CommandMenuList>
        <CommandMenuFooter />
      </CommandMenu>
    </CommandMenuDialog>
  );
}
