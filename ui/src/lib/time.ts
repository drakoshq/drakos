const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

const UNITS = [
  { secs: 7 * 86400, short: "w", long: "w" },
  { secs: 86400, short: "d", long: "d" },
  { secs: 3600, short: "h", long: "h" },
  { secs: 60, short: "m", long: "min" },
  { secs: 1, short: "s", long: "s" },
];

/** Compact age: "40s", "3m", "2h", "6d", "1w" (short) or "40 s", "3 min", "2 h" (long). */
export function formatAge(iso: string, now: Date, style: "short" | "long"): string {
  const secs = Math.max(0, Math.floor((now.getTime() - new Date(iso).getTime()) / 1000));
  const unit = UNITS.find((u) => secs >= u.secs) ?? UNITS[UNITS.length - 1]!;
  const n = Math.floor(secs / unit.secs);
  return style === "short" ? `${n}${unit.short}` : `${n} ${unit.long}`;
}

/** Day and month in UTC, e.g. "20 Nov". */
export function formatDay(iso: string): string {
  const d = new Date(iso);
  return `${d.getUTCDate()} ${MONTHS[d.getUTCMonth()]}`;
}
