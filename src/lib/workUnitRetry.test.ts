import { describe, expect, it } from "vitest";
import {
  countsAsWorkUnitFailure,
  isWorkUnitBlocked,
  loadWorkUnitFailures,
  MAX_WORK_UNIT_FAILURES,
  pickWorkUnit,
  recordWorkUnitFailure,
  saveWorkUnitFailures,
  WORK_UNIT_FAILURE_EXPIRY_MS,
  WORK_UNIT_FAILURE_RETRY_MS,
  WORK_UNIT_FAILURES_STORAGE_KEY,
  type WorkUnitFailures,
  workUnitKey,
} from "./workUnitRetry";

const ME = "urn:libp2p:me";
const OTHER = "urn:libp2p:other";
const CAMPAIGN = "campaign_1";

type Snapshot = Parameters<typeof pickWorkUnit>[0];

function snapshot(partial: Partial<Snapshot>): Snapshot {
  return { claims: [], contributions: [], verifications: [], workUnits: [], ...partial };
}

function claim(workUnitId: string, workerAgentId = ME, status = "claimed") {
  return { workUnitId, workerAgentId, status };
}

function unit(workUnitId: string, status = "open") {
  return { workUnitId, status, title: workUnitId };
}

function memoryStorage(initial: Record<string, string> = {}) {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => void data.set(key, value),
  };
}

function blockedBy(failures: WorkUnitFailures, now: number) {
  return (workUnitId: string) => isWorkUnitBlocked(failures, workUnitKey(CAMPAIGN, workUnitId), now);
}

describe("pickWorkUnit", () => {
  it("skips a blocked first claim and runs an eligible second claim", () => {
    const failures: WorkUnitFailures = new Map();
    const now = 1_000;
    recordWorkUnitFailure(failures, workUnitKey(CAMPAIGN, "u1"), now);
    const snap = snapshot({ claims: [claim("u1"), claim("u2")] });
    expect(pickWorkUnit(snap, ME, blockedBy(failures, now))).toEqual({ kind: "claim", workUnitId: "u2" });
  });

  it("does not run an abandoned unit again after a snapshot refresh", () => {
    const failures: WorkUnitFailures = new Map();
    const key = workUnitKey(CAMPAIGN, "u1");
    for (let i = 0; i < MAX_WORK_UNIT_FAILURES; i += 1) recordWorkUnitFailure(failures, key, 0);
    const later = 10 * WORK_UNIT_FAILURE_RETRY_MS;
    // A fresh snapshot still shows the claim (or the unit reopened after the claim expired).
    const fresh = snapshot({ claims: [claim("u1")], workUnits: [unit("u1"), unit("u2")] });
    expect(pickWorkUnit(fresh, ME, blockedBy(failures, later))).toEqual({
      kind: "open",
      unit: unit("u2"),
    });
    const reopened = snapshot({ workUnits: [unit("u1")] });
    expect(pickWorkUnit(reopened, ME, blockedBy(failures, later))).toBeNull();
  });

  it("falls through to open work when every held claim is blocked", () => {
    const failures: WorkUnitFailures = new Map();
    recordWorkUnitFailure(failures, workUnitKey(CAMPAIGN, "u1"), 0);
    const snap = snapshot({ claims: [claim("u1")], workUnits: [unit("u3")] });
    expect(pickWorkUnit(snap, ME, blockedBy(failures, 1))).toEqual({ kind: "open", unit: unit("u3") });
  });

  it("retries a unit once its backoff has passed", () => {
    const failures: WorkUnitFailures = new Map();
    recordWorkUnitFailure(failures, workUnitKey(CAMPAIGN, "u1"), 0);
    const snap = snapshot({ claims: [claim("u1")] });
    expect(pickWorkUnit(snap, ME, blockedBy(failures, WORK_UNIT_FAILURE_RETRY_MS - 1))).toBeNull();
    expect(pickWorkUnit(snap, ME, blockedBy(failures, WORK_UNIT_FAILURE_RETRY_MS))).toEqual({
      kind: "claim",
      workUnitId: "u1",
    });
  });

  it("ignores claims held by others, claims already submitted, and settled units", () => {
    const snap = snapshot({
      claims: [claim("u1", OTHER), claim("u2")],
      contributions: [
        { contributionId: "c2", workUnitId: "u2", workerAgentId: ME },
        { contributionId: "c3", workUnitId: "u3", workerAgentId: OTHER },
      ],
      verifications: [{ targetContributionId: "c3" }],
      workUnits: [unit("u3"), unit("u4", "claimed"), unit("u5")],
    });
    expect(pickWorkUnit(snap, ME, () => false)).toEqual({ kind: "open", unit: unit("u5") });
  });
});

describe("failure accounting", () => {
  it("does not count node gates or stale claim state as unit failures", () => {
    for (const message of [
      "Verifier duty active: clear 3 independently verifiable pending receipts before claiming or running new audit work.",
      "Worker backpressure active: 25 self-authored receipts awaiting independent verification; pause new audit work until the network clears below 25.",
      "P2P node has not started",
      "Work unit is already claimed by another node",
      "Claim the work unit before running it",
    ]) {
      expect(countsAsWorkUnitFailure(new Error(message)), message).toBe(false);
    }
  });

  it("counts model failures", () => {
    expect(
      countsAsWorkUnitFailure(
        "Model 'gpt-oss:20b' exhausted its output allowance on reasoning before emitting an answer",
      ),
    ).toBe(true);
    expect(countsAsWorkUnitFailure(new Error("Ollama returned 500 Internal Server Error"))).toBe(true);
  });

  it("abandons a unit only after the full budget", () => {
    const failures: WorkUnitFailures = new Map();
    const key = workUnitKey(CAMPAIGN, "u1");
    const farFuture = Number.MAX_SAFE_INTEGER;
    for (let i = 1; i < MAX_WORK_UNIT_FAILURES; i += 1) {
      expect(recordWorkUnitFailure(failures, key, 0)).toBe(i);
      expect(isWorkUnitBlocked(failures, key, WORK_UNIT_FAILURE_RETRY_MS)).toBe(false);
    }
    recordWorkUnitFailure(failures, key, 0);
    expect(isWorkUnitBlocked(failures, key, farFuture - WORK_UNIT_FAILURE_EXPIRY_MS)).toBe(true);
  });
});

describe("persistence", () => {
  it("round-trips through storage", () => {
    const storage = memoryStorage();
    const failures: WorkUnitFailures = new Map();
    recordWorkUnitFailure(failures, "c:u1", 100);
    saveWorkUnitFailures(storage, failures);
    expect(loadWorkUnitFailures(storage, 200).get("c:u1")).toEqual(failures.get("c:u1"));
  });

  it("drops expired records on load and rewrites storage", () => {
    const now = 10 * WORK_UNIT_FAILURE_EXPIRY_MS;
    const storage = memoryStorage({
      [WORK_UNIT_FAILURES_STORAGE_KEY]: JSON.stringify({
        "c:old": { failures: 6, retryAfter: 0, updatedAt: now - WORK_UNIT_FAILURE_EXPIRY_MS },
        "c:new": { failures: 1, retryAfter: now, updatedAt: now - 1 },
      }),
    });
    const loaded = loadWorkUnitFailures(storage, now);
    expect([...loaded.keys()]).toEqual(["c:new"]);
    expect(JSON.parse(storage.data.get(WORK_UNIT_FAILURES_STORAGE_KEY)!)).not.toHaveProperty("c:old");
  });

  it("tolerates corrupt or malformed storage", () => {
    expect(loadWorkUnitFailures(memoryStorage({ [WORK_UNIT_FAILURES_STORAGE_KEY]: "{not json" }), 0).size).toBe(0);
    const malformed = memoryStorage({
      [WORK_UNIT_FAILURES_STORAGE_KEY]: JSON.stringify({ "c:x": { failures: "3" }, "c:y": null }),
    });
    expect(loadWorkUnitFailures(malformed, 0).size).toBe(0);
    expect(loadWorkUnitFailures(undefined, 0).size).toBe(0);
  });
});
