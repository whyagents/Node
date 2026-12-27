import { describe, expect, it, vi } from "vitest";
import {
  attemptWorkUnit,
  countsAsWorkUnitFailure,
  isWorkUnitBlocked,
  loadWorkUnitFailures,
  MAX_WORK_UNIT_FAILURES,
  NO_PAUSE,
  notePause,
  pickWorkUnit,
  recordWorkUnitFailure,
  saveWorkUnitFailures,
  submitThenRefresh,
  WORK_UNIT_FAILURE_EXPIRY_MS,
  WORK_UNIT_FAILURE_RETRY_MS,
  WORK_UNIT_FAILURES_STORAGE_KEY,
  WORKER_PAUSE_MS,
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
    for (let i = 1; i < MAX_WORK_UNIT_FAILURES; i += 1) {
      expect(recordWorkUnitFailure(failures, key, 0)).toBe(i);
      expect(isWorkUnitBlocked(failures, key, WORK_UNIT_FAILURE_RETRY_MS)).toBe(false);
    }
    recordWorkUnitFailure(failures, key, 0);
    // Abandoned: blocked long after the backoff, until the record expires.
    expect(isWorkUnitBlocked(failures, key, WORK_UNIT_FAILURE_EXPIRY_MS - 1)).toBe(true);
  });
});

describe("submission and refresh sequence", () => {
  const KEY = workUnitKey(CAMPAIGN, "u1");
  const contribution = { receiptHash: "sha256:abc" };

  function withPriorFailures(count: number) {
    const failures: WorkUnitFailures = new Map();
    for (let i = 0; i < count; i += 1) recordWorkUnitFailure(failures, KEY, 0);
    return failures;
  }

  it("a dashboard refresh failure after a successful submission is not a failed run", async () => {
    const failures = withPriorFailures(MAX_WORK_UNIT_FAILURES - 1);
    const onRefreshError = vi.fn();
    const outcome = await attemptWorkUnit(
      failures,
      KEY,
      () =>
        submitThenRefresh(
          async () => contribution,
          async () => {
            throw new Error("get_network_dashboard failed");
          },
          onRefreshError,
        ),
      () => 1,
    );
    expect(outcome).toEqual({ kind: "submitted", result: contribution });
    expect(onRefreshError).toHaveBeenCalledOnce();
    expect(failures.has(KEY)).toBe(false);
  });

  it("refreshes after submitting, and only after", async () => {
    const order: string[] = [];
    const result = await submitThenRefresh(
      async () => {
        order.push("submit");
        return contribution;
      },
      async () => void order.push("refresh"),
    );
    expect(result).toBe(contribution);
    expect(order).toEqual(["submit", "refresh"]);
  });

  it("a model failure during submission counts, and does not refresh", async () => {
    const failures = withPriorFailures(MAX_WORK_UNIT_FAILURES - 1);
    const refresh = vi.fn(async () => undefined);
    const outcome = await attemptWorkUnit(
      failures,
      KEY,
      () =>
        submitThenRefresh(async () => {
          throw new Error("Model 'gpt-oss:20b' exhausted its output allowance on reasoning");
        }, refresh),
      () => 1,
    );
    expect(outcome).toMatchObject({ kind: "failed", failures: MAX_WORK_UNIT_FAILURES, abandoned: true });
    expect(refresh).not.toHaveBeenCalled();
  });

  it.each([
    "work unit claim has expired",
    "worker already submitted a contribution for this work unit",
    "work unit must be claimed by this worker before submission",
    "work unit is claimed by another worker",
    "work unit is already finalized by another contribution",
    "contribution already known",
    "Work unit was already settled by the network; local claim released.",
  ])("claim-state error %j is stale, not a failure", async (message) => {
    const failures = withPriorFailures(MAX_WORK_UNIT_FAILURES - 1);
    const outcome = await attemptWorkUnit(
      failures,
      KEY,
      async () => {
        throw message;
      },
      () => 1,
    );
    expect(outcome.kind).toBe("stale");
    expect(failures.get(KEY)?.failures).toBe(MAX_WORK_UNIT_FAILURES - 1);
  });

  it.each([
    "Verifier duty active: clear 1 independently verifiable pending receipt before claiming or running new audit work.",
    "GitHub rate limit reached for authenticated reads. CYPHES paused repository watching and will retry automatically. Retry at 2026-12-16 16:00:00 UTC.",
    "GitHub rate limit reached for unauthenticated reads. CYPHES paused repository watching; add a local GitHub token for higher quota. Retry at 2026-12-16 16:00:00 UTC.",
    "GitHub paused until 2026-12-16 16:00:00 UTC. GitHub rate limit reached for unauthenticated reads.",
  ])("pre-model gate %j is gated, not a failure, even on the last attempt", async (message) => {
    const failures = withPriorFailures(MAX_WORK_UNIT_FAILURES - 1);
    const outcome = await attemptWorkUnit(
      failures,
      KEY,
      async () => {
        throw new Error(message);
      },
      () => 1,
    );
    expect(outcome.kind).toBe("gated");
    expect(failures.get(KEY)?.failures).toBe(MAX_WORK_UNIT_FAILURES - 1);
    expect(isWorkUnitBlocked(failures, KEY, WORK_UNIT_FAILURE_RETRY_MS)).toBe(false);
  });
});

describe("expiry during continuous operation", () => {
  it("an abandoned unit unblocks after the expiry window without a reload", () => {
    const failures: WorkUnitFailures = new Map();
    const key = workUnitKey(CAMPAIGN, "u1");
    for (let i = 0; i < MAX_WORK_UNIT_FAILURES; i += 1) recordWorkUnitFailure(failures, key, 0);
    expect(isWorkUnitBlocked(failures, key, WORK_UNIT_FAILURE_EXPIRY_MS - 1)).toBe(true);
    const eightDays = 8 * 24 * 60 * 60 * 1000;
    expect(isWorkUnitBlocked(failures, key, eightDays)).toBe(false);
    // A fresh failure after expiry starts a new budget.
    expect(recordWorkUnitFailure(failures, key, eightDays)).toBe(1);
  });

  it("saving prunes expired records from the running map and storage", () => {
    const storage = memoryStorage();
    const failures: WorkUnitFailures = new Map();
    recordWorkUnitFailure(failures, "c:old", 0);
    recordWorkUnitFailure(failures, "c:new", WORK_UNIT_FAILURE_EXPIRY_MS);
    saveWorkUnitFailures(storage, failures, WORK_UNIT_FAILURE_EXPIRY_MS + 1);
    expect([...failures.keys()]).toEqual(["c:new"]);
    expect(Object.keys(JSON.parse(storage.data.get(WORK_UNIT_FAILURES_STORAGE_KEY)!))).toEqual(["c:new"]);
  });
});

describe("persistence", () => {
  it("round-trips through storage", () => {
    const storage = memoryStorage();
    const failures: WorkUnitFailures = new Map();
    recordWorkUnitFailure(failures, "c:u1", 100);
    saveWorkUnitFailures(storage, failures, 100);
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

describe("pausing a worker that keeps failing", () => {
  const run = (...outcomes: Parameters<typeof notePause>[1][]) =>
    outcomes.reduce((pause, outcome) => notePause(pause, outcome, 1_000), NO_PAUSE);

  it("pauses after three failures in a row, whatever the job", () => {
    expect(run("failed", "failed").until).toBe(0);
    expect(run("failed", "failed", "failed").until).toBe(1_000 + WORKER_PAUSE_MS);
  });
  it("starts over after a success, and ignores runs that say nothing about the computer", () => {
    expect(run("failed", "failed", "submitted", "failed", "failed").until).toBe(0);
    expect(run("failed", "gated", "stale", "failed").until).toBe(0);
    expect(run("failed", "gated", "failed", "stale", "failed").until).toBeGreaterThan(0);
  });
  it("pauses again when the one try after a pause fails too", () => {
    const paused = run("failed", "failed", "failed");
    const later = 1_000 + WORKER_PAUSE_MS;
    expect(notePause(paused, "failed", later).until).toBe(later + WORKER_PAUSE_MS);
    expect(notePause(paused, "submitted", later)).toEqual(NO_PAUSE);
  });
});
