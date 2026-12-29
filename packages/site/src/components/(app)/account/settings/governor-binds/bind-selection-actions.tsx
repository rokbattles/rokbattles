import { Search, Share2, Star, Unlink } from "lucide-react";
import { Button } from "@/components/ui/button";
import type { ClaimedGovernor } from "@/lib/types/current-user";
import type { BindActions } from "./bind-actions";

type BindSelectionActionsProps = BindActions & {
  selected: ClaimedGovernor[];
};

export function BindSelectionActions({
  selected,
  disabled,
  onSetDefault,
  onFindMore,
  onShare,
  onUnlink,
}: BindSelectionActionsProps) {
  if (!selected.length) {
    return null;
  }

  const single = selected.length === 1 ? selected[0] : undefined;

  return (
    <div className="flex flex-wrap items-center gap-2">
      {single ? (
        <>
          <Button
            outline
            disabled={disabled || single.default}
            onClick={() => onSetDefault(single.governorId)}
          >
            <Star data-slot="icon" aria-hidden="true" />
            Set default
          </Button>
          {!single.isShared ? (
            <Button outline disabled={disabled} onClick={() => onFindMore(single.governorId)}>
              <Search data-slot="icon" aria-hidden="true" />
              Find related governors
            </Button>
          ) : null}
        </>
      ) : null}
      <Button
        outline
        disabled={disabled || selected.some((bind) => bind.isShared)}
        onClick={() => onShare(selected)}
      >
        <Share2 data-slot="icon" aria-hidden="true" />
        Share
      </Button>
      <Button outline disabled={disabled} onClick={() => onUnlink(selected)}>
        <Unlink data-slot="icon" aria-hidden="true" />
        Unbind
      </Button>
    </div>
  );
}
