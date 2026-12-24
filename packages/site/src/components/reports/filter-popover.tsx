"use client";

import { Dialog } from "@base-ui/react/dialog";
import { Popover } from "@base-ui/react/popover";
import { useMediaQuery } from "@base-ui/react/unstable-use-media-query";
import { cn } from "cn";
import { ChevronDown, type LucideIcon, X } from "lucide-react";
import {
  type ComponentType,
  type MouseEventHandler,
  type ReactNode,
  type RefObject,
  Suspense,
  useCallback,
  useRef,
  useState,
} from "react";
import { Button } from "@/components/ui/button";
import type { ReportFilters } from "@/lib/reports-query";

export type FilterEditorProps = {
  filters: ReportFilters;
  apply: (changes: Partial<ReportFilters>) => void;
  cancel: () => void;
  inputRef: RefObject<HTMLInputElement | null>;
  focusDeferredInput?: () => void;
};

type FilterPopoverProps = {
  filters: ReportFilters;
  apply: (changes: Partial<ReportFilters>, trigger: HTMLButtonElement | null) => void;
  title: string;
  wide?: boolean;
  label: string;
  icon: LucideIcon;
  selection?: ReactNode;
  remove?: Partial<ReportFilters>;
  editor: ComponentType<FilterEditorProps>;
  preloadEditor?: () => void;
};

// On phones the keyboard can shrink only the visual viewport, leaving fixed
// elements and 100dvh behind it. Keep the open sheet above the keyboard.
function fitSheetToViewport(sheet: HTMLDivElement | null) {
  const viewport = window.visualViewport;
  if (!sheet || !viewport) return;

  const fit = () => {
    const height = viewport.scale === 1 ? viewport.height : window.innerHeight;
    const bottom = Math.max(0, window.innerHeight - viewport.offsetTop - height);
    sheet.style.bottom = `${bottom}px`;
    sheet.style.maxHeight = `calc(${height}px - 0.5rem)`;
    sheet.toggleAttribute("data-compact", height < 480);
    sheet.toggleAttribute("data-short", height < 340);
  };

  fit();
  viewport.addEventListener("resize", fit);
  viewport.addEventListener("scroll", fit);
  return () => {
    viewport.removeEventListener("resize", fit);
    viewport.removeEventListener("scroll", fit);
  };
}

export function FilterClearButton({
  label,
  onClick,
  className,
}: {
  label: string;
  className?: string;
  onClick: MouseEventHandler<HTMLButtonElement>;
}) {
  return (
    <button
      type="button"
      aria-label={label}
      className={cn(
        "mr-1 grid size-9 shrink-0 place-items-center self-center rounded-md text-zinc-400 hover:bg-white/10 hover:text-white focus-visible:outline-2 focus-visible:outline-blue-400",
        className
      )}
      onClick={onClick}
    >
      <X className="size-4" aria-hidden />
    </button>
  );
}

function useFilterLayout() {
  // Keep the current editor mounted across rotation so its draft survives.
  const [editorLayout, setEditorLayout] = useState<"sheet" | "popover" | null>(null);
  const mobile = useMediaQuery("(width < 40rem), (pointer: coarse) and (height < 32rem)", {});
  const layout = editorLayout ?? (mobile ? "sheet" : "popover");
  const open = editorLayout !== null;
  const setOpen = (show: boolean) => setEditorLayout(show ? layout : null);
  return { layout, open, setOpen };
}

export function FilterPopover({
  title,
  wide,
  label,
  icon: Icon,
  selection,
  remove,
  filters,
  apply,
  editor: Editor,
  preloadEditor,
}: FilterPopoverProps) {
  const { layout, open, setOpen } = useFilterLayout();
  const triggerRef = useRef<HTMLButtonElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const titleRef = useRef<HTMLHeadingElement>(null);
  const pendingInputFocus = useRef(false);

  const focusDeferredInput = useCallback(() => {
    // Only transfer focus if it is still on the temporary heading. Do not
    // steal focus from someone who has already moved to another control.
    if (pendingInputFocus.current && document.activeElement === titleRef.current) {
      inputRef.current?.focus({ preventScroll: true });
    }
    pendingInputFocus.current = false;
  }, []);

  function initialFocus(type: string) {
    // Opening the picker by touch should leave room to browse without a keyboard.
    pendingInputFocus.current = false;
    if (preloadEditor && !inputRef.current && titleRef.current) {
      pendingInputFocus.current = type !== "touch";
      return titleRef.current;
    }
    return type === "touch" ? true : (inputRef.current ?? true);
  }

  function commit(changes: Partial<ReportFilters>) {
    setOpen(false);
    apply(changes, triggerRef.current);
  }

  const trigger = (
    <button
      ref={triggerRef}
      onPointerEnter={preloadEditor}
      onFocus={preloadEditor}
      type="button"
      aria-label={selection ? `Edit ${label}` : label}
      className={cn(
        "inline-flex min-h-10 grow min-w-0 items-center gap-2 rounded-lg px-3 text-left outline-offset-2 focus-visible:outline-2 focus-visible:outline-blue-400 sm:min-h-9 sm:text-balance sm:leading-[18px] sm:@max-3xl/filters:gap-1 sm:@max-3xl/filters:px-2",
        selection && "pr-2",
        !wide && "max-sm:py-1"
      )}
    >
      {selection ?? (
        <>
          <Icon className="size-4 shrink-0 text-zinc-400" aria-hidden />
          {label}
          <ChevronDown
            className="ml-auto size-3.5 shrink-0 text-zinc-400 max-[360px]:hidden"
            aria-hidden
          />
        </>
      )}
    </button>
  );
  const editor = open && (
    <Suspense
      fallback={
        <>
          <p role="status" className="grid h-56 min-h-11 place-items-center text-zinc-400">
            Loading {title.toLowerCase()}…
          </p>
          <div className="flex justify-end border-t border-white/10 pt-3">
            <Button plain type="button" onClick={() => setOpen(false)}>
              Cancel
            </Button>
          </div>
        </>
      }
    >
      <Editor
        filters={filters}
        apply={commit}
        cancel={() => setOpen(false)}
        inputRef={inputRef}
        focusDeferredInput={focusDeferredInput}
      />
    </Suspense>
  );
  const panel =
    "flex flex-col gap-3 overflow-y-auto overscroll-contain bg-zinc-800 text-sm text-white shadow-xl ring-1 ring-white/15 outline-hidden";

  return (
    <div
      className={cn(
        "inline-flex min-w-0 max-w-full items-stretch rounded-lg border text-[13px] sm:text-sm font-medium transition-colors has-data-popup-open:border-blue-400/60",
        // Give a selected pair room for both portraits without stretching short labels.
        "min-h-12 sm:max-w-max sm:grow sm:@max-3xl/filters:text-[13px]",
        wide
          ? "col-span-full sm:basis-68 sm:@max-3xl/filters:basis-64"
          : "sm:basis-37 sm:@max-3xl/filters:basis-32",
        selection
          ? "border-blue-400/30 bg-blue-500/10 text-white hover:bg-blue-500/15"
          : "border-white/15 text-zinc-200 hover:border-white/25 hover:bg-white/5"
      )}
    >
      {layout === "sheet" ? (
        <Dialog.Root open={open} onOpenChange={setOpen}>
          <Dialog.Trigger render={trigger} />
          <Dialog.Portal className="relative z-50">
            <Dialog.Backdrop className="fixed inset-0 bg-black/55" />
            <Dialog.Popup
              ref={fitSheetToViewport}
              initialFocus={initialFocus}
              className={cn(
                panel,
                "group/sheet fixed inset-x-0 bottom-0 mx-auto max-w-lg max-h-[calc(100dvh-1rem)] rounded-t-2xl p-4 pb-[max(1rem,env(safe-area-inset-bottom))] data-compact:gap-1.5 data-compact:p-2"
              )}
            >
              <Dialog.Title
                ref={titleRef}
                tabIndex={preloadEditor ? -1 : undefined}
                className={cn(
                  "text-base font-semibold",
                  wide && "group-data-compact/sheet:sr-only"
                )}
              >
                {title}
              </Dialog.Title>
              {editor}
            </Dialog.Popup>
          </Dialog.Portal>
        </Dialog.Root>
      ) : (
        <Popover.Root open={open} onOpenChange={setOpen}>
          <Popover.Trigger render={trigger} />
          <Popover.Portal>
            <Popover.Positioner align="start" sideOffset={8} collisionPadding={12} className="z-50">
              <Popover.Popup
                initialFocus={initialFocus}
                className={cn(
                  panel,
                  "max-h-(--available-height) max-w-(--available-width) gap-4 rounded-xl p-4",
                  wide ? "w-[28rem]" : "w-[22rem]"
                )}
              >
                <Popover.Title
                  ref={titleRef}
                  tabIndex={preloadEditor ? -1 : undefined}
                  className="font-semibold"
                >
                  {title}
                </Popover.Title>
                {editor}
              </Popover.Popup>
            </Popover.Positioner>
          </Popover.Portal>
        </Popover.Root>
      )}
      {selection && remove ? (
        <FilterClearButton
          label={`Remove ${label}`}
          onClick={() => apply(remove, triggerRef.current)}
        />
      ) : null}
    </div>
  );
}

export function FilterActions({
  cancel,
  onApply,
  disabled,
}: {
  cancel: () => void;
  onApply: () => void;
  disabled?: boolean;
}) {
  return (
    <div className="flex items-center justify-end gap-2 border-t border-white/10 pt-3 group-data-short/sheet:pt-1 max-sm:*:flex-1">
      <Button type="button" plain onClick={cancel}>
        Cancel
      </Button>
      <Button color="blue" type="button" onClick={onApply} disabled={disabled}>
        Apply
      </Button>
    </div>
  );
}
