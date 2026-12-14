import type { ReactNode } from "react";

import { Switch } from "../components/Switch.tsx";
import { useAppSettings } from "../hooks/useAppSettings.ts";
import { parseCloseBehavior } from "../lib/close-behavior.ts";

type ToggleValue = "enabled" | "disabled";

const toggleOptions = [
  { label: "Enabled", value: "enabled" },
  { label: "Disabled", value: "disabled" },
] satisfies Array<{ label: string; value: ToggleValue }>;

function toggleValue(enabled: boolean): ToggleValue {
  return enabled ? "enabled" : "disabled";
}

export function SettingsPage(): ReactNode {
  const {
    settings,
    isLoading,
    pendingSetting,
    updateAutoUpdate,
    updateAutoStart,
    updateDiscordPresence,
    updateStartInTray,
    updateCloseBehavior,
  } = useAppSettings();

  const closeBehavior = settings?.close_behavior ?? "minimize_to_tray";
  const traySupported = settings?.tray_supported ?? true;
  const effectiveCloseBehavior =
    traySupported || closeBehavior !== "minimize_to_tray" ? closeBehavior : "quit";
  const isAutoUpdatePending = pendingSetting === "auto_update";
  const isAutoStartPending = pendingSetting === "auto_start";
  const isStartInTrayPending = pendingSetting === "start_in_tray";
  const isCloseBehaviorPending = pendingSetting === "close_behavior";
  const closeBehaviorOptions = [
    { disabled: !traySupported, label: "Minimize to tray", value: "minimize_to_tray" },
    { label: "Quit", value: "quit" },
  ];

  return (
    <section className="py-6">
      {isLoading ? (
        <div className="py-6 text-sm text-zinc-400">Loading settings...</div>
      ) : (
        <div className="space-y-3">
          {settings?.flatpak ? (
            <p className="py-2 text-sm/6 text-zinc-400">
              To update, install the latest Flatpak bundle. Automatic startup is unavailable in this
              package.
            </p>
          ) : null}
          <div className="flex items-center justify-between gap-4 py-2">
            <span className="text-sm/6 font-medium text-white">Auto update</span>
            <Switch
              label="Auto update"
              value={toggleValue(settings?.auto_update ?? true)}
              options={toggleOptions}
              disabled={isAutoUpdatePending || settings?.flatpak}
              onChange={(value) => updateAutoUpdate(value === "enabled")}
            />
          </div>

          <div className="flex items-center justify-between gap-4 py-2">
            <span className="text-sm/6 font-medium text-white">Auto start</span>
            <Switch
              label="Auto start"
              value={toggleValue(settings?.auto_start ?? true)}
              options={toggleOptions}
              disabled={isAutoStartPending || settings?.flatpak}
              onChange={(value) => updateAutoStart(value === "enabled")}
            />
          </div>

          {settings?.tray_supported ? (
            <div className="flex items-center justify-between gap-4 py-2">
              <span className="text-sm/6 font-medium text-white">Start in tray</span>
              <Switch
                label="Start in tray"
                value={toggleValue(settings.start_in_tray)}
                options={toggleOptions}
                disabled={isStartInTrayPending}
                onChange={(value) => updateStartInTray(value === "enabled")}
              />
            </div>
          ) : null}

          <div className="flex items-center justify-between gap-4 py-2">
            <span className="text-sm/6 font-medium text-white">Close behavior</span>
            <Switch
              label="Close behavior"
              value={effectiveCloseBehavior}
              options={closeBehaviorOptions}
              disabled={isCloseBehaviorPending}
              onChange={(value) => updateCloseBehavior(parseCloseBehavior(value))}
            />
          </div>

          <div className="flex items-center justify-between gap-4 py-2">
            <div>
              <span className="text-sm/6 font-medium text-white">Discord Rich Presence</span>
              <p className="text-sm/5 text-zinc-400">
                Show ROK Battles on your Discord profile while the app is running.
              </p>
            </div>
            <Switch
              label="Discord Rich Presence"
              value={toggleValue(settings?.discord_presence ?? false)}
              options={toggleOptions}
              disabled={!settings || pendingSetting === "discord_presence"}
              onChange={(value) => updateDiscordPresence(value === "enabled")}
            />
          </div>
        </div>
      )}
    </section>
  );
}
