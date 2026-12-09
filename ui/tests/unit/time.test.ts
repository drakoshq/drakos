import { expect, test } from "vitest";
import { formatAge, formatDay } from "../../src/lib/time";

const now = new Date("2026-12-07T12:00:00Z");

test("short ages", () => {
  expect(formatAge("2026-12-07T11:59:20Z", now, "short")).toBe("40s");
  expect(formatAge("2026-12-07T11:58:00Z", now, "short")).toBe("2m");
  expect(formatAge("2026-12-07T10:00:00Z", now, "short")).toBe("2h");
  expect(formatAge("2026-12-01T12:00:00Z", now, "short")).toBe("6d");
  expect(formatAge("2026-11-30T12:00:00Z", now, "short")).toBe("1w");
  expect(formatAge("2026-11-09T12:00:00Z", now, "short")).toBe("4w");
});

test("long ages", () => {
  expect(formatAge("2026-12-07T11:57:00Z", now, "long")).toBe("3 min");
  expect(formatAge("2026-12-07T10:00:00Z", now, "long")).toBe("2 h");
  expect(formatAge("2026-12-07T11:59:20Z", now, "long")).toBe("40 s");
  expect(formatAge("2026-12-04T12:00:00Z", now, "long")).toBe("3 d");
  expect(formatAge("2026-11-30T12:00:00Z", now, "long")).toBe("1 w");
});

test("future and equal times read as 0", () => {
  expect(formatAge("2026-12-07T12:00:00Z", now, "short")).toBe("0s");
  expect(formatAge("2026-12-08T12:00:00Z", now, "short")).toBe("0s");
});

test("days", () => {
  expect(formatDay("2026-11-20T09:00:00Z")).toBe("20 Nov");
  expect(formatDay("2026-12-07T09:00:00Z")).toBe("7 Dec");
});
