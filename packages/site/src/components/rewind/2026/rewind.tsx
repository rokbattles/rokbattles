"use client";

import { ChevronLeft, RotateCcw } from "lucide-react";
import {
  type MouseEvent,
  type PointerEvent,
  useEffect,
  useEffectEvent,
  useRef,
  useState,
} from "react";
import { beacons, chapters, finale } from "@/lib/rewind/2026/chapters";
import type { startJourney } from "@/lib/rewind/2026/journey";
import { Caption } from "./caption";
import { Dispatch } from "./dispatch";
import styles from "./rewind.module.css";

const beaconIndexes = [0, 1, 2];

export function Rewind() {
  const [stage, setStage] = useState(0);
  const [beaconMask, setBeaconMask] = useState(0);
  const [traveling, setTraveling] = useState(false);
  const [ready, setReady] = useState(false);

  const pointerStart = useRef<{ x: number; y: number }>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const markers = useRef<HTMLDivElement>(null);
  const journey = useRef<ReturnType<typeof startJourney>>(null);

  const { action } = chapters[stage];
  const isLit = (index: number) => Boolean(beaconMask & (1 << index));
  const nextBeacon = beaconIndexes.find((index) => !isLit(index));
  const lightingBeacons = stage === beacons && nextBeacon !== undefined;

  useEffect(() => {
    const element = canvas.current;
    const context = element.getContext("webgl2", { antialias: true, alpha: false });
    let active = true;

    function disposeJourney() {
      active = false;
      element.removeEventListener("webglcontextlost", fallback);
      journey.current?.destroy();
      journey.current = null;
    }

    function fallback() {
      if (!active) return;

      disposeJourney();
      element.hidden = true;
      setTraveling(false);
      setReady(true);
    }

    if (!context) {
      fallback();
      return;
    }

    element.addEventListener("webglcontextlost", fallback);

    import("@/lib/rewind/2026/journey")
      .then(({ startJourney }) => {
        if (!active) return;

        journey.current = startJourney(element, context, markers.current);
        setReady(true);
      })
      .catch(fallback);

    return disposeJourney;
  }, []);

  function lightBeacons(mask: number) {
    setBeaconMask(mask);
    journey.current?.light(mask);
  }

  function navigate(direction: "back" | "forward", beacon = nextBeacon) {
    if (!ready || traveling) return;

    if (lightingBeacons && direction === "forward") {
      lightBeacons(beaconMask | (1 << beacon));
      return;
    }

    const next = direction === "back" ? Math.max(0, stage - 1) : (stage + 1) % chapters.length;
    if (next === stage) return;

    function arrive() {
      setStage(next);
      setTraveling(false);

      // Going back from the finale keeps the chain record unlocked.
      if (next < beacons) lightBeacons(0);
    }

    if (!journey.current) {
      arrive();
      return;
    }

    setTraveling(true);
    journey.current.travel(next, arrive);
  }

  const onKey = useEffectEvent((event: KeyboardEvent) => {
    if (event.repeat || event.metaKey || event.altKey || event.ctrlKey) return;

    const activate = event.key === "Enter" || event.key === " ";

    if (event.key === "ArrowLeft") {
      navigate("back");
    } else if (
      event.key === "ArrowRight" ||
      (activate && !(event.target instanceof HTMLButtonElement))
    ) {
      event.preventDefault();
      navigate("forward");
    }
  });

  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => onKey(event);
    window.addEventListener("keydown", handleKeyDown);

    return () => window.removeEventListener("keydown", handleKeyDown);
  }, []);

  function handlePointerDown(event: PointerEvent) {
    pointerStart.current = { x: event.clientX, y: event.clientY };
  }

  function handlePointerMove(event: PointerEvent) {
    const x = (event.clientX / innerWidth) * 2 - 1;
    const y = (event.clientY / innerHeight) * 2 - 1;

    journey.current?.look(x, y);
  }

  function isDrag(event: MouseEvent) {
    const start = pointerStart.current;

    return Boolean(start && Math.hypot(event.clientX - start.x, event.clientY - start.y) > 10);
  }

  function handlePointerUp(event: PointerEvent) {
    if (!event.isPrimary || event.button !== 0 || !pointerStart.current || stage === finale) return;
    if ((event.target as Element).closest("button") || isDrag(event)) return;

    navigate("forward");
  }

  function handleClickCapture(event: MouseEvent) {
    if (event.detail && isDrag(event)) event.stopPropagation();

    pointerStart.current = null;
  }

  return (
    <main
      className={styles.world}
      aria-label="ROK Battles 2026 Rewind"
      data-traveling={traveling}
      data-final={stage === finale}
      onPointerDown={handlePointerDown}
      onPointerUp={handlePointerUp}
      onClickCapture={handleClickCapture}
      onPointerMove={handlePointerMove}
      onPointerLeave={() => journey.current?.look(0, 0)}
    >
      <canvas ref={canvas} />
      <div className={styles.vignette} />
      <div aria-live="polite" aria-atomic="true" className={styles.words}>
        <Caption key={stage} stage={stage} revealed={!lightingBeacons} />
      </div>
      {stage > 0 && (
        <button
          type="button"
          aria-label="Back"
          disabled={traveling}
          className={styles.back}
          onClick={() => navigate("back")}
        >
          <ChevronLeft />
        </button>
      )}
      <div className={styles.markers} ref={markers}>
        {lightingBeacons ? (
          beaconIndexes.map((i) => (
            <button
              key={i}
              type="button"
              aria-label={`Light beacon ${i + 1}`}
              disabled={isLit(i) || traveling}
              className={styles.spark}
              style={{ left: `${25 + i * 25}%` }}
              onClick={() => navigate("forward", i)}
            />
          ))
        ) : (
          <button
            key={action}
            type="button"
            aria-label={action}
            disabled={!ready || traveling}
            className={
              stage === 0 ? styles.dispatch : stage === finale ? styles.replay : styles.spark
            }
            onClick={() => navigate("forward")}
          >
            {stage === 0 ? <Dispatch /> : stage === finale ? <RotateCcw /> : null}
          </button>
        )}
      </div>
    </main>
  );
}
