const shortDate = new Intl.DateTimeFormat("en-US", {
  month: "short",
  day: "numeric",
  timeZone: "UTC",
});

const fullDate = new Intl.DateTimeFormat("en-US", {
  month: "long",
  day: "numeric",
  year: "numeric",
  timeZone: "UTC",
});

const dateValue = (value: string) => new Date(`${value}T00:00:00Z`);

export function formatChartDayTick(value: string): string {
  return shortDate.format(dateValue(value));
}

export function formatChartDay(value: string): string {
  return fullDate.format(dateValue(value));
}
