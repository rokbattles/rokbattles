"use client";

import { Combobox } from "@base-ui/react/combobox";
import { cn } from "cn";
import { Check, Search, UserRound } from "lucide-react";
import { useRef, useState } from "react";
import { CommanderIcon } from "@/components/commander-icon";
import {
  commanderChoices,
  commanderPairs,
  commanderSlotLabel,
  getCommanderLabel,
  type CommanderSlot as Slot,
} from "./filter-options";
import { FilterActions, FilterClearButton, type FilterEditorProps } from "./filter-popover";

export function CommanderSelection({ slot, id }: { slot: Slot; id: number | null }) {
  const name = id ? getCommanderLabel(id) : `${slot.position} commander`;
  return (
    <span className="flex min-w-0 items-center gap-1.5 text-left">
      <span
        aria-hidden
        className="grid size-9 shrink-0 place-items-center max-[360px]:size-7 group-data-short/sheet:size-7"
      >
        {id ? (
          <CommanderIcon id={id} alt={name} awakened className="size-full" sizes="36px" />
        ) : (
          <UserRound className="size-5 text-zinc-500" />
        )}
      </span>
      <span
        title={name}
        className="line-clamp-2 text-[13px]/4 font-medium wrap-anywhere max-[360px]:text-xs"
      >
        {name}
      </span>
    </span>
  );
}

function searchKey(value: string) {
  return value
    .normalize("NFD")
    .toLowerCase()
    .replaceAll("æ", "ae")
    .replace(/[^\p{L}\p{N}]/gu, "");
}

function matchesCommander({ id, name }: { id: number; name: string }, query: string) {
  return String(id) === query || searchKey(name).includes(query);
}

// The 224px picker shows up to six rows. Keep one extra screen of portraits
// mounted on each side, while Base UI navigates the complete filtered list.
const ROW_HEIGHT = 44;
const VISIBLE_ROWS = 6;

export function CommanderEditor({
  filters,
  apply,
  cancel,
  inputRef,
  initialSlot = commanderPairs.either[0],
}: FilterEditorProps) {
  const slots = commanderPairs[initialSlot.side];
  const [primary, secondary] = slots;
  const [draft, setDraft] = useState(() => ({
    [primary.key]: filters[primary.key],
    [secondary.key]: filters[secondary.key],
  }));
  const [active, setActive] = useState<Slot>(() => initialSlot);
  const [query, setQuery] = useState("");
  const search = searchKey(query);
  const other = active === primary ? secondary : primary;
  const excludedId = draft[other.key];
  const items = commanderChoices.filter(
    (item) => item.id !== excludedId && (!search || matchesCommander(item, search))
  );
  const listRef = useRef<HTMLDivElement>(null);
  const [start, setStart] = useState(0);
  const [highlight, setHighlight] = useState(-1);

  function resetList() {
    setStart(0);
    listRef.current?.scrollTo(0, 0);
  }

  function revealOption(index: number) {
    const list = listRef.current;
    if (!list || index < 0) return;
    const top = index * ROW_HEIGHT;
    if (top < list.scrollTop) list.scrollTop = top;
    else if (top + ROW_HEIGHT > list.scrollTop + list.clientHeight) {
      list.scrollTop = top + ROW_HEIGHT - list.clientHeight;
    }
  }

  function focusSlot(slot: Slot, focusSearch = false) {
    setActive(slot);
    setQuery("");
    // A touch user may be choosing portraits without typing. Keep the keyboard
    // closed until they tap the search box.
    if (focusSearch || !window.matchMedia("(pointer: coarse)").matches) {
      inputRef.current?.focus({ preventScroll: true });
    }
    resetList();
  }

  function selectCommander(id: number) {
    if (id === excludedId) return;
    setDraft({ ...draft, [active.key]: id });
    focusSlot(!draft[secondary.key] ? secondary : active);
  }

  return (
    <>
      <div className="grid gap-1.5 sm:grid-cols-2">
        {slots.map((slot) => {
          const id = draft[slot.key];
          return (
            <div
              key={slot.key}
              className={cn(
                "flex h-12 min-w-0 rounded-lg border group-data-short/sheet:h-9",
                active === slot
                  ? "border-blue-400/70 bg-blue-500/15"
                  : "border-white/10 hover:bg-white/5"
              )}
            >
              <button
                type="button"
                aria-pressed={active === slot}
                aria-label={commanderSlotLabel(slot, id)}
                className={cn(
                  "flex min-w-0 grow items-center gap-1 rounded-lg pl-2 text-left focus-visible:outline-2 focus-visible:outline-blue-400",
                  !id && "pr-10"
                )}
                onClick={(event) => focusSlot(slot, event.detail === 0)}
              >
                <CommanderSelection slot={slot} id={id} />
              </button>
              {id ? (
                <FilterClearButton
                  label={`Clear ${slot.position}`}
                  onClick={(event) => {
                    setDraft({ ...draft, [slot.key]: null });
                    focusSlot(slot, event.detail === 0);
                  }}
                />
              ) : null}
            </div>
          );
        })}
      </div>
      <Combobox.Root
        autoHighlight
        inline
        open
        virtualized
        items={items}
        filter={null}
        inputValue={query}
        itemToStringLabel={(item) => item.name}
        value={commanderChoices.find(({ id }) => id === draft[active.key]) ?? null}
        isItemEqualToValue={(item, value) => item.id === value.id}
        onValueChange={(option) => {
          if (option) selectCommander(option.id);
        }}
        onInputValueChange={(value, details) => {
          if (details.reason === "input-change" || details.reason === "input-clear") {
            setQuery(value);
            resetList();
          }
        }}
        onItemHighlighted={(_, details) => {
          setHighlight(details.index);
          if (details.reason !== "pointer") revealOption(details.index);
        }}
      >
        <div className="relative">
          <Search
            className="absolute left-3 top-1/2 size-4 -translate-y-1/2 text-zinc-400"
            aria-hidden
          />
          <Combobox.Input
            ref={inputRef}
            aria-label={`Search ${active.position} commanders`}
            placeholder="Search commanders"
            className="w-full rounded-lg border border-white/15 bg-zinc-900 py-2 pr-11 pl-9 text-base outline-none placeholder:text-zinc-400 focus:border-blue-400 sm:text-sm"
          />
          {query ? (
            <FilterClearButton
              label="Clear search"
              onClick={() => focusSlot(active, true)}
              className="absolute top-1/2 right-0 -translate-y-1/2"
            />
          ) : null}
        </div>
        <Combobox.Empty className="grid h-56 min-h-11 place-items-center text-zinc-400 empty:hidden">
          No commanders found.
        </Combobox.Empty>
        <Combobox.List
          ref={listRef}
          aria-label="Commanders"
          className="-mx-1 h-56 min-h-11 overflow-y-auto overscroll-contain [overflow-anchor:none]"
          hidden={items.length === 0}
          onScroll={(event) => {
            const first = Math.floor(event.currentTarget.scrollTop / ROW_HEIGHT);
            setStart(Math.max(0, first - VISIBLE_ROWS));
          }}
        >
          <div className="relative" style={{ height: items.length * ROW_HEIGHT }}>
            {items.map((item, index) => {
              // aria-activedescendant must still resolve when the user scrolls
              // away from the highlighted option with the pointer.
              if (index !== highlight && (index < start || index >= start + VISIBLE_ROWS * 3)) {
                return null;
              }
              return (
                <Combobox.Item
                  key={item.id}
                  index={index}
                  aria-posinset={index + 1}
                  aria-setsize={items.length}
                  style={{ height: ROW_HEIGHT, top: index * ROW_HEIGHT }}
                  value={item}
                  onPointerDownCapture={(event) => {
                    // WebKit suppresses the tap's click if pointerdown is canceled.
                    if (event.pointerType === "touch") event.preventBaseUIHandler();
                  }}
                  // Skipping pointerdown also skips Base UI's drag tracking. Only commit
                  // on click so a tap's synthetic mouseup cannot fill the next slot.
                  onMouseUp={(event) => event.preventBaseUIHandler()}
                  className="absolute inset-x-0 flex cursor-pointer items-center gap-2 rounded-lg px-2 outline-none data-highlighted:bg-white/10 data-selected:text-blue-300"
                >
                  <span aria-hidden>
                    <CommanderIcon
                      id={item.id}
                      alt={item.name}
                      awakened
                      className="size-10"
                      sizes="40px"
                    />
                  </span>
                  <span className="grow">{item.name}</span>
                  <Combobox.ItemIndicator>
                    <Check className="size-4" aria-hidden />
                  </Combobox.ItemIndicator>
                </Combobox.Item>
              );
            })}
          </div>
        </Combobox.List>
      </Combobox.Root>
      <FilterActions
        cancel={cancel}
        onApply={() => apply(draft)}
        disabled={!!draft[primary.key] && draft[primary.key] === draft[secondary.key]}
      />
    </>
  );
}
