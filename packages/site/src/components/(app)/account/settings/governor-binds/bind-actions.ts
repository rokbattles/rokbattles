import type { ClaimedGovernor } from "@/lib/types/current-user";

export type BindActions = {
  disabled: boolean;
  onSetDefault: (id: number) => void;
  onFindMore: (id: number) => void;
  onShare: (binds: ClaimedGovernor[]) => void;
  onUnlink: (binds: ClaimedGovernor[]) => void;
};
