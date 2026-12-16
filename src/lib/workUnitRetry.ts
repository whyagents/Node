// Retry budget for the desktop auto worker.
//
// A work unit that fails on this node's model (e.g. the model never emits an
// answer within the output cap) fails the same way on every retry. Without a
// budget the auto loop re-runs the still-claimed unit every tick and starves
// every other unit. Mirrors the headless daemon in src-tauri/src/autonomous.rs
// (MAX_TOTAL_ATTEMPTS_BEFORE_ABANDON). Abandonment is local only: the unit stays
// open for other workers.

export const WORK_UNIT_FAILURE_RETRY_MS = 15 * 60 * 1000;
export const MAX_WORK_UNIT_FAILURES = 6;
/** Records untouched for this long are dropped, so the store cannot grow without bound. */
export const WORK_UNIT_FAILURE_EXPIRY_MS = 7 * 24 * 60 * 60 * 1000;
export const WORK_UNIT_FAILURES_STORAGE_KEY = "cyphes.autoWorkUnitFailures.v1";

export type WorkUnitFailureRecord = {
  failures: number;
  retryAfter: number;
  updatedAt: number;
};

export type WorkUnitFailures = Map<string, WorkUnitFailureRecord>;

type StorageLike = Pick<Storage, "getItem" | "setItem">;

export function workUnitKey(campaignId: string, workUnitId: string) {
  return `${campaignId}:${workUnitId}`;
}

export function pruneExpiredFailures(failures: WorkUnitFailures, now: number) {
  let removed = false;
  for (const [key, record] of failures) {
    if (now - record.updatedAt >= WORK_UNIT_FAILURE_EXPIRY_MS) {
      failures.delete(key);
      removed = true;
    }
  }
  return removed;
}

export function loadWorkUnitFailures(storage: StorageLike | undefined, now: number): WorkUnitFailures {
  const failures: WorkUnitFailures = new Map();
  try {
    const raw = storage?.getItem(WORK_UNIT_FAILURES_STORAGE_KEY);
    if (!raw) return failures;
    const parsed = JSON.parse(raw) as Record<string, Partial<WorkUnitFailureRecord>>;
    for (const [key, record] of Object.entries(parsed)) {
      if (typeof record?.failures !== "number" || typeof record.retryAfter !== "number") continue;
      failures.set(key, {
        failures: record.failures,
        retryAfter: record.retryAfter,
        updatedAt: typeof record.updatedAt === "number" ? record.updatedAt : record.retryAfter,
      });
    }
  } catch {
    return new Map();
  }
  if (pruneExpiredFailures(failures, now)) saveWorkUnitFailures(storage, failures);
  return failures;
}

export function saveWorkUnitFailures(storage: StorageLike | undefined, failures: WorkUnitFailures) {
  try {
    storage?.setItem(WORK_UNIT_FAILURES_STORAGE_KEY, JSON.stringify(Object.fromEntries(failures)));
  } catch {
    // Best effort; the in-memory map still bounds this session.
  }
}

export function isWorkUnitBlocked(failures: WorkUnitFailures, key: string, now: number) {
  const record = failures.get(key);
  if (!record) return false;
  return record.failures >= MAX_WORK_UNIT_FAILURES || now < record.retryAfter;
}

export function recordWorkUnitFailure(failures: WorkUnitFailures, key: string, now: number) {
  const count = (failures.get(key)?.failures ?? 0) + 1;
  failures.set(key, {
    failures: count,
    retryAfter: now + WORK_UNIT_FAILURE_RETRY_MS,
    updatedAt: now,
  });
  return count;
}

function errorMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

/**
 * Errors that say the unit's claim or settlement state changed under us. The
 * caller refreshes the snapshot and moves on; they say nothing about the model.
 */
export function isStaleWorkUnitStateError(error: unknown) {
  const message = errorMessage(error);
  return (
    /already settled|already has submitted or reviewed work|already has reviewed work|already claimed by another node/i.test(
      message,
    ) ||
    /only open work units can be claimed|claim the work unit before running it|work unit claim is missing locally/i.test(
      message,
    )
  );
}

/**
 * Errors raised before the model ran, by node-level gates (verifier duty,
 * worker backpressure, node not started). Retrying later is correct, and they
 * must not count against the unit: three verifier interruptions would
 * otherwise abandon a unit the model never attempted.
 */
export function isNodeGateError(error: unknown) {
  return /verifier duty active|worker backpressure active|p2p node has not started/i.test(
    errorMessage(error),
  );
}

/** Whether a failed run should count toward abandoning the unit. */
export function countsAsWorkUnitFailure(error: unknown) {
  return !isStaleWorkUnitStateError(error) && !isNodeGateError(error);
}

type SnapshotLike = {
  claims: { workUnitId: string; workerAgentId: string; status: string }[];
  contributions: { contributionId: string; workUnitId: string; workerAgentId: string }[];
  verifications: { targetContributionId: string }[];
  workUnits: { workUnitId: string; status: string; title: string }[];
};

export type WorkPick<S extends SnapshotLike> =
  | { kind: "claim"; workUnitId: string }
  | { kind: "open"; unit: S["workUnits"][number] }
  | null;

/**
 * Next unit this node should work on in one campaign: an unblocked claim it
 * already holds (oldest first), else an unblocked open unit. Blocked units are
 * skipped individually, so one failing unit never hides the others.
 */
export function pickWorkUnit<S extends SnapshotLike>(
  snapshot: S,
  agentId: string | null | undefined,
  isBlocked: (workUnitId: string) => boolean,
): WorkPick<S> {
  if (!agentId) return null;
  const claim = snapshot.claims.find(
    (item) =>
      item.workerAgentId === agentId &&
      item.status === "claimed" &&
      !isBlocked(item.workUnitId) &&
      !snapshot.contributions.some(
        (contribution) =>
          contribution.workUnitId === item.workUnitId && contribution.workerAgentId === agentId,
      ),
  );
  if (claim) return { kind: "claim", workUnitId: claim.workUnitId };

  const unitByContribution = new Map(
    snapshot.contributions.map((item) => [item.contributionId, item.workUnitId]),
  );
  const settled = new Set<string>();
  for (const verification of snapshot.verifications) {
    const unitId = unitByContribution.get(verification.targetContributionId);
    if (unitId) settled.add(unitId);
  }
  const unit = snapshot.workUnits.find(
    (item) => item.status === "open" && !settled.has(item.workUnitId) && !isBlocked(item.workUnitId),
  );
  return unit ? { kind: "open", unit } : null;
}
