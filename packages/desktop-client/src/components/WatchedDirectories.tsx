import type { ReactNode } from "react";

import type { DirectoryLoadState } from "../hooks/useWatchedDirectories.ts";
import { Button } from "./Button.tsx";

type WatchedDirectoriesProps = {
  dirs: string[];
  loadState: DirectoryLoadState;
  onRetry: () => void;
  onRemove: (dir: string) => void;
};

export function WatchedDirectories({
  dirs,
  loadState,
  onRetry,
  onRemove,
}: WatchedDirectoriesProps): ReactNode {
  const hasDirs = dirs.length > 0;

  return (
    <section className="mt-4 border-t border-white/10">
      {loadState === "loading" ? (
        <div className="py-6 text-sm text-zinc-400">Loading directories...</div>
      ) : loadState === "failed" ? (
        <div className="flex items-center justify-between gap-4 py-4">
          <p role="alert" className="text-sm text-red-300">
            Could not load watched directories.
          </p>
          <Button variant="outline" onClick={onRetry}>
            Retry
          </Button>
        </div>
      ) : hasDirs ? (
        <ul className="divide-y divide-white/10">
          {dirs.map((dir) => (
            <li key={dir} className="flex items-center justify-between gap-4 py-3">
              <div className="min-w-0">
                <p className="truncate text-sm/6 font-medium text-zinc-200">{dir}</p>
              </div>
              <button
                type="button"
                onClick={() => onRemove(dir)}
                className="rounded-lg px-2 py-1 text-sm/5 font-medium text-zinc-400 hover:bg-white/5 hover:text-white"
              >
                Remove
              </button>
            </li>
          ))}
        </ul>
      ) : (
        <div className="py-6 text-sm text-zinc-400">No directories are being watched.</div>
      )}
    </section>
  );
}
