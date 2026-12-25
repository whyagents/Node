import { describe, expect, it } from "vitest";
import { readoutFor, type ReadoutState } from "./Readout";

const online: ReadoutState = {
  native: true,
  status: "online",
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
};

describe("Node window status", () => {
  it("does not claim a connection in a browser or while connecting", () => {
    expect(readoutFor({ ...online, native: false }).phase).toBe("Browser preview");
    expect(readoutFor({ ...online, status: "starting" }).phase).toBe("Connecting");
    expect(readoutFor({ ...online, status: "error" }).phase).toBe("Connection error");
  });
  it("starts in automatic verification without requiring a model", () => {
    expect(readoutFor(online).title).toBe("Welcome to WHY.");
    expect(readoutFor({ ...online, checks: 1 }).text).toContain("1 receipt today");
  });
  it("shows a pending network check separately from a local review", () => {
    const status = readoutFor({ ...online, verified: 3, total: 4, waiting: 1, progress: 75 });
    expect(status.progressLabel).toBe("Network receipts verified");
    expect(status.text).toContain("3 of 4");
  });
  it("distinguishes missing models and idle workers from active reviews", () => {
    const worker = { ...online, worker: true };
    expect(readoutFor(worker).title).toBe("Choose a model");
    expect(readoutFor({ ...worker, hasModel: true }).title).toBe("Waiting for work");
    expect(readoutFor({ ...worker, reviewing: true, progress: 67 }).percent).toBe(67);
  });
  it("keeps the current review visible until the worker finishes", () => {
    expect(readoutFor({ ...online, reviewing: true }).phase).toBe("Finishing review");
    expect(readoutFor({ ...online, participated: true }).title).toBe("Worker off");
  });
});
