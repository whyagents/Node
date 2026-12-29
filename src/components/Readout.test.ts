import { describe, expect, it } from "vitest";
import type { CreditAllocation } from "@/types";
import { checksToday, creditsToday, networkReachable, OFFLINE_AFTER_MS, readoutFor, type ReadoutState } from "./Readout";

const online: ReadoutState = {
  native: true,
  status: "online",
  offline: false,
  checks: 0,
  worker: false,
  hasModel: false,
  reviewing: false,
  finished: false,
  progress: 0,
  verified: 0,
  total: 0,
  waiting: 0,
  participated: false,
  returning: false,
  findingModels: false,
  held: 0,
  lastRunError: null,
  pausedUntil: 0,
};

describe("Node window status", () => {
  it("does not claim a connection in a browser or while connecting", () => {
    expect(readoutFor({ ...online, native: false }).phase).toBe("Browser preview");
    expect(readoutFor({ ...online, status: "starting" }).phase).toBe("Connecting");
    expect(readoutFor({ ...online, status: "error" }).phase).toBe("Connection error");
  });
  it("starts in automatic verification without requiring a model", () => {
    expect(readoutFor(online).title).toBe("Welcome to WHY.");
    expect(readoutFor({ ...online, checks: 1 }).title).toBe("On the job");
    expect(readoutFor({ ...online, checks: 1 }).text).toContain("1 receipt today");
  });
  it("shows a pending network check separately from a local review", () => {
    const status = readoutFor({ ...online, verified: 3, total: 4, waiting: 1, progress: 75 });
    expect(status.receipts).toBe(true);
    expect(status.text).toContain("3 of 4");
    expect(readoutFor({ ...online, reviewing: true }).receipts).toBeUndefined();
  });
  it("distinguishes missing models and idle workers from active reviews", () => {
    const worker = { ...online, worker: true };
    expect(readoutFor(worker).title).toBe("Choose a model");
    expect(readoutFor({ ...worker, hasModel: true }).title).toBe("Ready for work");
    expect(readoutFor({ ...worker, reviewing: true, progress: 67 }).percent).toBe(67);
  });
  it("says why an idle worker is not reviewing", () => {
    const idle = { ...online, worker: true, hasModel: true };
    expect(readoutFor({ ...idle, held: 27 }).text).toContain("27 of your reviews");
    expect(readoutFor({ ...idle, held: 27, finished: true }).title).toBe("Worker is waiting");
    expect(readoutFor({ ...idle, held: 27, reviewing: true }).phase).toBe("Reviewing code");
    expect(readoutFor({ ...idle, lastRunError: "server returned 500" }).text).toContain("server returned 500");
    const paused = readoutFor({ ...idle, lastRunError: "The AI needed more than 9 minutes.", pausedUntil: Date.now() + 60_000 });
    expect(paused.phase).toBe("Worker paused");
    expect(paused.text).toContain("more than 9 minutes");
    expect(paused.text).toContain("keeps checking receipts");
    expect(readoutFor({ ...idle, hasModel: false, findingModels: true }).title).toBe("Checking for models");
  });
  it("keeps the current review visible until the worker finishes", () => {
    expect(readoutFor({ ...online, reviewing: true }).phase).toBe("Finishing review");
    expect(readoutFor({ ...online, participated: true }).text).toContain("Start the worker");
  });
  it("says so when the network cannot be reached, but keeps a running review on screen", () => {
    expect(readoutFor({ ...online, offline: true }).phase).toBe("Offline");
    expect(readoutFor({ ...online, offline: true, worker: true, reviewing: true }).phase).toBe("Reviewing code");
  });
  it("waits for two tries at the relay before it says offline", () => {
    // The app tries every 15 seconds, and one answer may take 10.
    expect(OFFLINE_AFTER_MS).toBeGreaterThan(2 * 15_000 + 10_000);
  });
  it("is online only with the relay linked, however many peers are linked", () => {
    expect(networkReachable({ relay_configured: true, relay_connected: true }, 0)).toBe(true);
    expect(networkReachable({ relay_configured: true, relay_connected: false }, 2)).toBe(false);
    expect(networkReachable(null, 2)).toBe(false);
  });
  it("counts a linked peer as online on a network that has no relay", () => {
    expect(networkReachable({ relay_configured: false, relay_connected: false }, 1)).toBe(true);
    expect(networkReachable({ relay_configured: false, relay_connected: false }, 0)).toBe(false);
  });
  it("does not call the worker off for someone who only checks receipts", () => {
    expect(readoutFor({ ...online, returning: true }).text).not.toContain("worker");
  });
  it("leaves the balance in its place while receipts are checked", () => {
    const checking = readoutFor({ ...online, verified: 4538, total: 4550, waiting: 12, progress: 100 });
    expect(checking.title).toBe("Checking receipts");
    expect(checking.text).toBe("4,538 of 4,550 network receipts verified");
    expect(checking.receipts).toBe(true);
    expect(checking.percent).toBeUndefined();
  });
  it("counts today's checks from the credit records", () => {
    const now = new Date(2026, 11, 21, 18);
    const credit = (verification: number, issuedAt?: Date) =>
      ({ buckets: { participation: 0, verification, coverage: 0, finding: 0, bonusAllocationPlaceholder: 0 }, issuedAt: issuedAt?.toISOString() }) as CreditAllocation;
    const list = [credit(40, new Date(2026, 11, 21, 9)), credit(4, new Date(2026, 11, 21, 1)), credit(40, new Date(2026, 11, 20, 23)), credit(0, new Date(2026, 11, 21, 9)), credit(40)];
    expect(checksToday(list, now)).toBe(2);
  });
  it("adds up every credit issued on the local day, for reviews and for checks", () => {
    const now = new Date(2026, 11, 21, 12);
    const credit = (total: number, issuedAt?: Date) => ({ total, issuedAt: issuedAt?.toISOString() }) as CreditAllocation;
    const list = [credit(40, new Date(2026, 11, 21, 0, 1)), credit(4, new Date(2026, 11, 21, 11)), credit(9, new Date(2026, 11, 20, 23, 59)), credit(7)];
    expect(creditsToday(list, now)).toBe(44);
    expect(creditsToday([], now)).toBe(0);
  });
});
