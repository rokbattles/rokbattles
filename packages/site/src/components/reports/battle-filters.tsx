"use client";

import { cn } from "cn";
import { ArrowRight, Search } from "lucide-react";
import { useId, useRef, useState } from "react";
import { arkMatches, parseReportId, rolesOverlap, seasons } from "@/lib/reports-query";
import { battleTypes, buildings, sides } from "./filter-options";
import { FilterActions, FilterClearButton, type FilterEditorProps } from "./filter-popover";

type ChoiceProps<T extends string> = {
  label: string;
  options: Partial<Record<T, string>>;
  value: T | null;
  onChange: (value: T | null) => void;
  disabled?: (value: T) => boolean;
  optional?: boolean;
};

function Choices<T extends string>({
  label,
  options,
  value,
  onChange,
  disabled,
  optional = true,
}: ChoiceProps<T>) {
  const name = useId();
  const sideChoice = options === sides;
  const items: (T | null)[] = Object.keys(options) as T[];
  if (optional) items.unshift(null);

  return (
    <fieldset className="min-w-0">
      <legend className="mb-2 text-xs font-medium text-zinc-400">{label}</legend>
      <div
        className={cn(
          "grid gap-1.5",
          sideChoice ? "grid-cols-2 min-[380px]:grid-cols-[auto_auto_auto_auto]" : "grid-cols-2"
        )}
      >
        {items.map((item) => (
          <label
            key={item ?? "all"}
            className={cn(
              "relative inline-flex min-h-9 grow cursor-pointer items-center justify-center rounded-md border px-1 py-1 text-center text-[13px] sm:text-sm has-focus-visible:outline-2 has-focus-visible:outline-offset-2 has-focus-visible:outline-blue-400 has-disabled:cursor-not-allowed has-disabled:opacity-40 sm:min-h-8",
              items.length % 2 === 1 && item === null && "col-span-2",
              value === item
                ? "border-blue-400/50 bg-blue-500/15 text-blue-200"
                : "border-white/10 hover:bg-white/5"
            )}
          >
            <input
              type="radio"
              className="sr-only"
              name={name}
              checked={value === item}
              disabled={item !== null && disabled?.(item)}
              onChange={() => onChange(item)}
            />
            {item === null ? (sideChoice ? "No filter" : "Any") : options[item]}
          </label>
        ))}
      </div>
    </fieldset>
  );
}

export function BattleTypeEditor({ filters, apply, cancel }: FilterEditorProps) {
  const [{ type, subtype }, setDraft] = useState(() => ({
    type: filters.type,
    subtype: filters.subtype,
  }));
  return (
    <>
      <Choices
        label="Map"
        options={battleTypes}
        value={type}
        onChange={(next) => setDraft({ type: next, subtype: null })}
        optional={false}
      />
      {type === "kvk" || type === "ark" ? (
        <Choices
          label={type === "kvk" ? "Season" : "Match"}
          options={type === "kvk" ? seasons : arkMatches}
          value={subtype}
          onChange={(next) => setDraft({ type, subtype: next })}
        />
      ) : null}
      <FilterActions cancel={cancel} onApply={() => apply({ type, subtype })} disabled={!type} />
    </>
  );
}

export function BattleRoleEditor({ filters, apply, cancel }: FilterEditorProps) {
  const [draft, setDraft] = useState(() => ({
    rally: filters.rally,
    garrison: filters.garrison,
    building: filters.building,
    openField: filters.openField,
  }));
  const { rally, garrison, building, openField } = draft;

  return (
    <>
      <label className="flex cursor-pointer items-center gap-2">
        <input
          type="checkbox"
          className="size-4 accent-blue-500"
          checked={!!openField}
          onChange={(event) =>
            setDraft({
              openField: event.target.checked ? "1" : null,
              rally: null,
              garrison: null,
              building: null,
            })
          }
        />
        Open field only
      </label>
      {!openField && (
        <>
          <Choices
            label="Rally"
            options={sides}
            disabled={(value) => rolesOverlap(value, garrison)}
            value={rally}
            onChange={(value) => setDraft({ ...draft, rally: value })}
          />
          <Choices
            label="Garrison"
            options={sides}
            disabled={(value) => rolesOverlap(rally, value)}
            value={garrison}
            onChange={(value) =>
              setDraft({ ...draft, garrison: value, building: value ? building : null })
            }
          />
          {garrison ? (
            <Choices
              label="Building"
              options={buildings}
              value={building}
              onChange={(value) => setDraft({ ...draft, building: value })}
            />
          ) : null}
        </>
      )}
      <FilterActions cancel={cancel} onApply={() => apply(draft)} />
    </>
  );
}

export function GovernorFilter({
  playerId,
  apply,
}: {
  playerId: number | null;
  apply: FilterEditorProps["apply"];
}) {
  const input = useRef<HTMLInputElement>(null);
  const [draft, setDraft] = useState<string | null>(null);
  const hint = useId();
  const current = playerId?.toString() ?? "";
  const value = draft ?? current;
  const id = parseReportId(value.trim());
  const invalid = !!value.trim() && !id;
  const editing = value !== current;

  function commit(next: number | null) {
    setDraft(null);
    apply({ playerId: next });
  }

  return (
    <form
      className={cn(
        "relative col-span-full flex min-h-12 min-w-0 items-center rounded-lg border pl-3 text-zinc-400 focus-within:border-blue-400 sm:w-44 sm:@max-3xl/filters:w-36",
        playerId
          ? "border-blue-400/30 bg-blue-500/10 hover:bg-blue-500/15"
          : "border-white/15 hover:border-white/25",
        invalid && "border-red-400 focus-within:border-red-400"
      )}
      onSubmit={(event) => {
        event.preventDefault();
        if (!invalid) commit(id);
      }}
    >
      <Search className="size-4 shrink-0" aria-hidden />
      <input
        ref={input}
        type="text"
        inputMode="numeric"
        enterKeyHint="search"
        autoComplete="off"
        aria-label="Governor ID"
        aria-describedby={hint}
        aria-invalid={invalid}
        placeholder="Governor ID"
        value={value}
        onChange={(event) => setDraft(event.target.value)}
        onKeyDown={(event) => {
          if (event.key === "Escape") setDraft(null);
        }}
        className="min-w-0 grow self-stretch bg-transparent px-2 text-base font-medium text-white tabular-nums outline-none placeholder:text-[13px] placeholder:text-zinc-300 aria-invalid:pb-4 sm:text-sm sm:placeholder:text-sm"
      />
      <GovernorAction
        playerId={playerId}
        editing={editing}
        valid={!invalid}
        clearing={!id}
        onClear={() => {
          if (editing) setDraft(null);
          else commit(null);
          input.current?.focus();
        }}
      />
      <span
        id={hint}
        aria-live="polite"
        className={
          invalid
            ? "pointer-events-none absolute bottom-0.5 left-9 text-xs text-red-300"
            : "sr-only"
        }
      >
        {invalid ? "Invalid ID" : "Press Enter to match the sender or an opponent."}
      </span>
    </form>
  );
}

function GovernorAction({
  playerId,
  editing,
  valid,
  clearing,
  onClear,
}: {
  playerId: number | null;
  editing: boolean;
  valid: boolean;
  clearing: boolean;
  onClear: () => void;
}) {
  if (editing && valid) {
    return (
      <button
        type="submit"
        aria-label={clearing ? "Clear governor ID" : "Apply governor ID"}
        className="mr-1 grid size-9 shrink-0 place-items-center rounded-md text-blue-300 hover:bg-white/10 focus-visible:outline-2 focus-visible:outline-blue-400"
      >
        <ArrowRight className="size-4" aria-hidden />
      </button>
    );
  }
  if (!editing && !playerId) return null;
  return (
    <FilterClearButton
      label={editing ? "Cancel governor edit" : `Remove Governor #${playerId}`}
      onClick={onClear}
    />
  );
}
