import { useEffect, useState } from "react";
import { t } from "./strings";
import type { TabStatus } from "./types";

export interface WaitingItem {
  id: string;
  name: string;
  status: TabStatus;
  since: number;
}

const waitingStatuses: TabStatus[] = ["permission", "yourTurn"];

export function isWaiting(status: TabStatus) {
  return waitingStatuses.includes(status);
}

export function elapsed(ms: number) {
  const s = Math.max(0, Math.floor(ms / 1000));
  if (s < 60) return `${s} ${t.secondsShort}`;
  const m = Math.floor(s / 60);
  if (m < 60) return `${m} ${t.minutesShort}`;
  const h = Math.floor(m / 60);
  return m % 60 === 0 ? `${h} ${t.hoursShort}` : `${h} ${t.hoursShort} ${m % 60} ${t.minutesShort}`;
}

export function WaitingList({ items, onOpen }: { items: WaitingItem[]; onOpen: (id: string) => void }) {
  const [now, setNow] = useState(Date.now());
  const any = items.length > 0;

  useEffect(() => {
    if (!any) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, [any]);

  if (!any) return <p className="side-empty">{t.waitingEmpty}</p>;

  const sorted = [...items].sort((a, b) => a.since - b.since);
  return (
    <div className="project-list">
      {sorted.map((item) => (
        <button key={item.id} className="project-item waiting-item" title={t.status[item.status]} onClick={() => onOpen(item.id)}>
          <span className={`status-dot ${item.status}`} />
          <span className="project-name">{item.name}</span>
          <span className={`waiting-time ${item.status}`}>{elapsed(now - item.since)}</span>
        </button>
      ))}
    </div>
  );
}
