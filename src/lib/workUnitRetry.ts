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
export const WORK_UNIT_FAILURES_STORAGE_KEY = "why.mainnet.autoWorkUnitFailures.v1";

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
    if (isExpired(record, now)) {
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
  if (pruneExpiredFailures(failures, now)) saveWorkUnitFailures(storage, failures, now);
  return failures;
}

/** Writes the map to storage, pruning expired records first. */
export function saveWorkUnitFailures(
  storage: StorageLike | undefined,
  failures: WorkUnitFailures,
  now: number,
) {
  pruneExpiredFailures(failures, now);
  try {
    storage?.setItem(WORK_UNIT_FAILURES_STORAGE_KEY, JSON.stringify(Object.fromEntries(failures)));
  } catch {
    // Best effort; the in-memory map still bounds this session.
  }
}

function isExpired(record: WorkUnitFailureRecord, now: number) {
  return now - record.updatedAt >= WORK_UNIT_FAILURE_EXPIRY_MS;
}

/** Expired records never block, so expiry takes effect without a restart. */
export function isWorkUnitBlocked(failures: WorkUnitFailures, key: string, now: number) {
  const record = failures.get(key);
  if (!record || isExpired(record, now)) return false;
  return record.failures >= MAX_WORK_UNIT_FAILURES || now < record.retryAfter;
}

export function recordWorkUnitFailure(failures: WorkUnitFailures, key: string, now: number) {
  const previous = failures.get(key);
  const count = (previous && !isExpired(previous, now) ? previous.failures : 0) + 1;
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
 * Backend messages (src-tauri: commands.rs, store.rs) that say the unit's claim
 * or settlement state changed under us. The caller refreshes the snapshot and
 * moves on; they say nothing about the model. After a refresh the unit is no
 * longer selectable (claim expired or taken, work already submitted or
 * settled), so these cannot loop.
 */
const STALE_WORK_UNIT_STATE_PATTERNS = [
  /already settled/i, // "Work unit was already settled by the network; local claim released."
  /already has submitted or reviewed work/i,
  /already has reviewed work/i,
  /already finalized by another contribution/i,
  /already claimed by another node/i,
  /claimed by another worker/i,
  /worker already submitted a contribution for this work unit/i,
  /contribution already known|contribution receipt hash already known/i,
  /work unit claim has expired/i,
  /must be claimed by this worker before submission/i,
  /only open work units can be claimed/i,
  /claim the work unit before running it/i,
  /work unit claim is missing locally/i,
];

export function isStaleWorkUnitStateError(error: unknown) {
  const message = errorMessage(error);
  return STALE_WORK_UNIT_STATE_PATTERNS.some((pattern) => pattern.test(message));
}

/**
 * Errors raised before the model ran, by node-level gates. Retrying later is
 * correct, and they must not count against the unit: a few verifier
 * interruptions or a GitHub rate limit would otherwise abandon a unit the
 * model never attempted.
 */
const NODE_GATE_PATTERNS = [
  /verifier duty active/i,
  /worker backpressure active/i,
  /p2p node has not started/i,
  // github.rs: source fetch is paused until the rate-limit window resets.
  /github rate limit reached/i, // "GitHub rate limit reached for (un)authenticated reads. ..."
  /github paused until/i, // "GitHub paused until <time>. ..."
];

export function isNodeGateError(error: unknown) {
  const message = errorMessage(error);
  return NODE_GATE_PATTERNS.some((pattern) => pattern.test(message));
}

/** Whether a failed run should count toward abandoning the unit. */
export function countsAsWorkUnitFailure(error: unknown) {
  return !isStaleWorkUnitStateError(error) && !isNodeGateError(error);
}

/**
 * Submit, then refresh the dashboard. Once `submit` resolves the work is
 * signed and recorded, so a failing refresh is reported, never thrown: it must
 * not turn a successful submission into a failed run.
 */
export async function submitThenRefresh<T>(
  submit: () => Promise<T>,
  refresh: () => Promise<unknown>,
  onRefreshError: (error: unknown) => void = (error) =>
    console.warn("Dashboard refresh after submission failed", error),
): Promise<T> {
  const result = await submit();
  try {
    await refresh();
  } catch (error) {
    onRefreshError(error);
  }
  return result;
}

export type WorkUnitAttempt<T> =
  | { kind: "submitted"; result: T }
  | { kind: "stale"; error: unknown }
  | { kind: "gated"; error: unknown }
  | { kind: "failed"; error: unknown; failures: number; abandoned: boolean };

/**
 * One run of a claimed unit with its retry accounting. Only a failed run that
 * reached the model counts; success clears the unit's record.
 */
export async function attemptWorkUnit<T>(
  failures: WorkUnitFailures,
  key: string,
  run: () => Promise<T>,
  now: () => number,
): Promise<WorkUnitAttempt<T>> {
  let result: T;
  try {
    result = await run();
  } catch (error) {
    if (isStaleWorkUnitStateError(error)) return { kind: "stale", error };
    if (isNodeGateError(error)) return { kind: "gated", error };
    const count = recordWorkUnitFailure(failures, key, now());
    return { kind: "failed", error, failures: count, abandoned: count >= MAX_WORK_UNIT_FAILURES };
  }
  failures.delete(key);
  return { kind: "submitted", result };
}

/**
 * After this many failed runs in a row, whatever the job, the computer is the likely
 * cause. The worker then waits, tries one job, and waits again if that fails too.
 * Mirrors src-tauri/src/autonomous.rs.
 */
export const FAILURES_BEFORE_PAUSE = 3;
export const WORKER_PAUSE_MS = 60 * 60 * 1000;

export type WorkerPause = { failuresInARow: number; until: number };
export const NO_PAUSE: WorkerPause = { failuresInARow: 0, until: 0 };

export function notePause(pause: WorkerPause, outcome: WorkUnitAttempt<unknown>["kind"], now: number): WorkerPause {
  if (outcome === "submitted") return NO_PAUSE;
  if (outcome !== "failed") return pause;
  const failuresInARow = Math.min(pause.failuresInARow + 1, FAILURES_BEFORE_PAUSE);
  return { failuresInARow, until: failuresInARow === FAILURES_BEFORE_PAUSE ? now + WORKER_PAUSE_MS : 0 };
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
