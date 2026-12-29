"use client";

import { cn } from "cn";
import { Menu } from "lucide-react";
import dynamic from "next/dynamic";
import type React from "react";
import { useRef, useState } from "react";
import { NavbarItem } from "@/components/ui/navbar";
import { SidebarContext } from "./sidebar-context";

const MobileSidebar = dynamic(() => import("./mobile-sidebar").then((mod) => mod.MobileSidebar), {
  loading: () => (
    <span role="status" className="sr-only">
      Loading navigation…
    </span>
  ),
});

export function SidebarLayout({
  breadcrumbs,
  sidebar,
  children,
  fullWidth = false,
}: React.PropsWithChildren<{
  breadcrumbs: React.ReactNode;
  sidebar: React.ReactNode;
  fullWidth?: boolean;
}>) {
  const [showSidebar, setShowSidebar] = useState(false);
  const [hasOpenedSidebar, setHasOpenedSidebar] = useState(false);
  const navigationTrigger = useRef<HTMLButtonElement>(null);
  const [collapsed, setCollapsed] = useState(false);

  return (
    <div className="relative isolate flex min-h-svh w-full max-lg:flex-col bg-zinc-900 lg:bg-zinc-950">
      {/* Sidebar on desktop */}
      <div className={cn("fixed top-2 bottom-0 left-0 max-lg:hidden", collapsed ? "w-16" : "w-60")}>
        <SidebarContext value={{ collapsed, toggle: () => setCollapsed((value) => !value) }}>
          {sidebar}
        </SidebarContext>
      </div>

      {/* Sidebar on mobile */}
      {hasOpenedSidebar && (
        <MobileSidebar
          open={showSidebar}
          close={() => setShowSidebar(false)}
          finalFocus={navigationTrigger}
        >
          {sidebar}
        </MobileSidebar>
      )}

      {/* Content */}
      <div
        className={cn(
          "flex flex-1 flex-col pb-2 lg:min-w-0 lg:pt-2 lg:pr-2",
          collapsed ? "lg:pl-16" : "lg:pl-60"
        )}
      >
        <div className="flex min-w-0 grow flex-col lg:rounded-lg lg:bg-zinc-900 lg:shadow-xs lg:ring-1 lg:ring-white/10">
          <header className="flex min-h-14 items-center gap-3 border-white/10 border-b bg-zinc-950/40 px-4 py-2 lg:rounded-t-lg lg:gap-4 lg:px-6 lg:py-1">
            <NavbarItem
              className="shrink-0 lg:hidden"
              ref={navigationTrigger}
              onClick={() => {
                setHasOpenedSidebar(true);
                setShowSidebar(true);
              }}
              aria-label="Open navigation"
              aria-haspopup="dialog"
            >
              <Menu data-slot="icon" aria-hidden="true" />
            </NavbarItem>
            <div className="min-w-0 flex-1">{breadcrumbs}</div>
          </header>
          <main className="min-w-0 grow p-6 lg:p-10">
            <div className={cn("mx-auto w-full", !fullWidth && "max-w-6xl")}>{children}</div>
          </main>
        </div>
      </div>
    </div>
  );
}
