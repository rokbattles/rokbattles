"use client";

import { type JSX, useEffect, useState } from "react";
import type { BattleCardData, OverlayBranding, OverlayCommander } from "@/lib/(app)/types/overlay";
import { BattleCards } from "./battle-cards";
import { startOverlayPolling } from "./overlay-polling";

type Battle = BattleCardData & { expiresAt: number };
type Feed = { items: Battle[]; serverTime: number; branding: OverlayBranding };

type BattleOverlayProps = {
  token: string;
  commanders: Record<string, OverlayCommander>;
};

export function BattleOverlay({ token, commanders }: BattleOverlayProps): JSX.Element {
  const [feed, setFeed] = useState<Feed>({ items: [], serverTime: 0, branding: "text_watermark" });
  const [now, setNow] = useState(0);
  const [status, setStatus] = useState("connecting");

  useEffect(() => {
    let clock = { server: 0, received: performance.now() };

    const expiryTimer = setInterval(() => {
      setNow(clock.server + performance.now() - clock.received);
    }, 1000);

    const stopPolling = startOverlayPolling<Feed>(token, {
      onFeed(next) {
        clock = { server: next.serverTime, received: performance.now() };
        setNow(next.serverTime);
        setFeed(next);
        setStatus("live");
      },
      onUnavailable() {
        setFeed({ items: [], serverTime: 0, branding: "text_watermark" });
        setStatus("unavailable");
      },
      onReconnect() {
        setStatus("reconnecting");
      },
    });

    return () => {
      stopPolling();
      clearInterval(expiryTimer);
    };
  }, [token]);
  const visibleBattles = feed.items.filter((battle) => battle.expiresAt > now).slice(0, 7);
  return (
    <BattleCards
      battles={visibleBattles}
      commanders={commanders}
      branding={feed.branding}
      status={status}
    />
  );
}
