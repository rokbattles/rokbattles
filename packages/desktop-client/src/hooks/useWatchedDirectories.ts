import { open } from "@tauri-apps/plugin-dialog";
import { useCallback, useEffect, useReducer, useRef } from "react";

import type { BannerType } from "../lib/banner.ts";
import {
  addDirs,
  discoverMailcacheDirs,
  listDirs,
  removeDir,
  reprocessAll,
} from "../lib/tauri-client.ts";

type ShowBanner = (type: BannerType, message: string) => void;

export type DirectoryLoadState = "loading" | "ready" | "failed";

type WatchedDirectoriesState = {
  dirs: string[];
  isAdding: boolean;
  isDiscovering: boolean;
  isReprocessing: boolean;
  loadState: DirectoryLoadState;
};

type WatchedDirectoriesAction =
  | { type: "loadingStarted" }
  | { type: "dirsLoaded"; dirs: string[] }
  | { type: "dirsLoadFailed" }
  | { type: "addStarted" }
  | { type: "addFinished" }
  | { type: "discoverStarted" }
  | { type: "discoverFinished" }
  | { type: "reprocessStarted" }
  | { type: "reprocessFinished" };

type UseWatchedDirectoriesResult = WatchedDirectoriesState & {
  retry: () => Promise<void>;
  handleAdd: () => Promise<void>;
  handleDiscover: () => Promise<void>;
  handleRemove: (dir: string) => Promise<void>;
  handleReprocess: () => Promise<void>;
};

const initialWatchedDirectoriesState: WatchedDirectoriesState = {
  dirs: [],
  isAdding: false,
  isDiscovering: false,
  isReprocessing: false,
  loadState: "loading",
};

export function useWatchedDirectories(showBanner: ShowBanner): UseWatchedDirectoriesResult {
  const [state, dispatch] = useReducer(watchedDirectoriesReducer, initialWatchedDirectoriesState);
  const addPending = useRef(false);
  const discoverPending = useRef(false);
  const refreshVersion = useRef(0);

  const refresh = useCallback(async () => {
    const version = ++refreshVersion.current;
    try {
      dispatch({ type: "loadingStarted" });
      const dirs = await listDirs();
      if (version === refreshVersion.current) {
        const valid = Array.isArray(dirs) && dirs.every((dir) => typeof dir === "string");
        dispatch(valid ? { type: "dirsLoaded", dirs } : { type: "dirsLoadFailed" });
      }
    } catch {
      if (version === refreshVersion.current) {
        dispatch({ type: "dirsLoadFailed" });
      }
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleAdd = useCallback(async () => {
    // React state updates do not synchronously disable the button. Guard the entire
    // operation so repeated clicks cannot open multiple native dialogs.
    if (addPending.current) {
      return;
    }
    addPending.current = true;

    try {
      dispatch({ type: "addStarted" });
      // The watcher reloads directories from config. Selecting a folder must not
      // wait for watcher shutdown, or change an intentionally paused watcher.

      const selection = await open({
        multiple: true,
        directory: true,
      });
      if (!selection || selection.length === 0) {
        return;
      }

      const selectedDirs = Array.isArray(selection) ? selection : [selection];
      await addDirs(selectedDirs);
      await refresh();
    } catch {
      showBanner("error", "Could not add the selected directories. Please try again.");
    } finally {
      addPending.current = false;
      dispatch({ type: "addFinished" });
    }
  }, [refresh, showBanner]);

  const handleRemove = useCallback(
    async (dir: string) => {
      try {
        await removeDir(dir);
        await refresh();
      } catch {
        showBanner("error", "Could not remove the directory. Please try again.");
      }
    },
    [refresh, showBanner]
  );

  const handleDiscover = useCallback(async () => {
    if (discoverPending.current) {
      return;
    }

    discoverPending.current = true;

    try {
      dispatch({ type: "discoverStarted" });

      const result = await discoverMailcacheDirs();
      let bannerType: BannerType = "error";

      if (result.incomplete) {
        bannerType = "info";
      } else if (result.added_dirs.length > 0) {
        bannerType = "success";
      } else if (result.already_watched_dirs.length > 0) {
        bannerType = "info";
      }

      await refresh();
      showBanner(bannerType, result.message);
    } catch {
      showBanner(
        "error",
        "Could not finish directory discovery. Please try again or add folders manually."
      );
    } finally {
      discoverPending.current = false;
      dispatch({ type: "discoverFinished" });
    }
  }, [refresh, showBanner]);

  const handleReprocess = useCallback(async () => {
    try {
      dispatch({ type: "reprocessStarted" });
      await reprocessAll();
    } catch {
      showBanner("error", "Could not reprocess reports. Please try again.");
    } finally {
      dispatch({ type: "reprocessFinished" });
    }
  }, [showBanner]);

  return {
    ...state,
    retry: refresh,
    handleAdd,
    handleDiscover,
    handleRemove,
    handleReprocess,
  };
}

function watchedDirectoriesReducer(
  state: WatchedDirectoriesState,
  action: WatchedDirectoriesAction
): WatchedDirectoriesState {
  switch (action.type) {
    case "loadingStarted":
      return { ...state, loadState: "loading" };
    case "dirsLoaded":
      return { ...state, dirs: action.dirs, loadState: "ready" };
    case "dirsLoadFailed":
      return { ...state, loadState: "failed" };
    case "addStarted":
      return { ...state, isAdding: true };
    case "addFinished":
      return { ...state, isAdding: false };
    case "discoverStarted":
      return { ...state, isDiscovering: true };
    case "discoverFinished":
      return { ...state, isDiscovering: false };
    case "reprocessStarted":
      return { ...state, isReprocessing: true };
    case "reprocessFinished":
      return { ...state, isReprocessing: false };
  }
}
