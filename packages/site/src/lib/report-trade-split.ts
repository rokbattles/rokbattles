import type { ReportsListItem } from "./types/reports-list";

export function reportTradeSplit(reports: Pick<ReportsListItem, "battles" | "summary">[]) {
  const single = { ahead: 0, even: 0, behind: 0, noPoints: 0 };
  const multiple = { ...single };

  for (const { battles, summary } of reports) {
    const group = battles > 1 ? multiple : single;
    const sender = summary.sender.killPoints;
    const opponent = summary.opponent.killPoints;
    // The displayed percentage is rounded and uses 0 when only the sender scored.
    if (sender === 0 && opponent === 0) group.noPoints++;
    else if (sender > opponent) group.ahead++;
    else if (sender < opponent) group.behind++;
    else group.even++;
  }

  return { single, multiple };
}
