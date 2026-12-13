import { useEffect, useRef } from "react";
import { chapters, finale } from "@/lib/rewind/2026/chapters";
import styles from "./rewind.module.css";

const numberFormat = new Intl.NumberFormat("en-US");

function Count({ value }: { value: number }) {
  const node = useRef<HTMLSpanElement>(null);
  const formatted = numberFormat.format(value);

  useEffect(() => {
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;

    const start = performance.now();
    let frame: number;

    function count(now: number) {
      const progress = Math.min(1, Math.max(0, (now - start) / 1150));
      const current = Math.round(value * (1 - (1 - progress) ** 4));
      node.current.textContent = numberFormat.format(current);

      if (progress < 1) frame = requestAnimationFrame(count);
    }

    count(start);

    return () => cancelAnimationFrame(frame);
  }, [value]);

  return (
    <>
      <span aria-hidden="true" ref={node}>
        {formatted}
      </span>
      <span className={styles.hidden}>{formatted}</span>
    </>
  );
}

export function Caption({ stage, revealed }: { stage: number; revealed: boolean }) {
  if (stage === 0) {
    return (
      <h1 className={styles.title}>
        <span className={styles.label}>ROK Battles</span>
        <span className={styles.gold}>2026</span>
        <i>Rewind</i>
      </h1>
    );
  }

  if (stage === finale) {
    return (
      <h1 className={styles.wish}>
        <i>Happy Holidays</i>
        <span className={styles.label}>ROK Battles</span>
      </h1>
    );
  }

  const { headline, details, record } = chapters[stage];
  const [label, value] = headline;
  const fontSize = `min(${143 / numberFormat.format(value).length}vw, 13svh, 130px)`;

  return (
    <div className={styles.caption}>
      <h1 className={styles.label}>{label}</h1>
      {revealed && (
        <div className={styles.gold} style={{ fontSize }}>
          <Count value={value} />
        </div>
      )}
      {revealed && record?.governor && (
        <div className={styles.record}>
          {record.count && (
            <>
              <span>Most battles</span>
              <strong>
                <Count value={record.count} />
              </strong>
            </>
          )}
          <bdi>{record.governor}</bdi>
        </div>
      )}
      {details && (
        <div className={styles.details}>
          {details.map(([name, amount]) => (
            <div key={name}>
              <span>{name}</span>
              <strong>
                <Count value={amount} />
              </strong>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}
