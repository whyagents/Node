import { memo, type ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { Info } from "./layout/Details";
import { CREDIT_RATE } from "@/lib/balance";
import type { CreditAllocation, NetworkInfo, NodeStatus } from "@/types";

export interface ReadoutState {
  native: boolean;
  status: NodeStatus;
  offline: boolean;
  checks: number;
  worker: boolean;
  hasModel: boolean;
  reviewing: boolean;
  finished: boolean;
  campaign?: string;
  scope?: string;
  phase?: string;
  progress: number;
  verified: number;
  total: number;
  waiting: number;
  participated: boolean;
  returning: boolean;
  findingModels: boolean;
  held: number;
  lastRunError: string | null;
  /** When a worker that kept failing tries again, in ms; 0 when it is not paused. */
  pausedUntil: number;
}

// Receipts this node verified on the current local day. The credit records are the
// complete list: the node verifies in the background, where the screen sees no event.
export function checksToday(allocations: CreditAllocation[], now = new Date()) {
  const day = now.toDateString();
  return allocations.filter(
    (item) => (item.buckets?.verification ?? 0) > 0 && item.issuedAt && new Date(item.issuedAt).toDateString() === day,
  ).length;
}

// What those records added up to on the current local day.
export function creditsToday(allocations: CreditAllocation[], now = new Date()) {
  const day = now.toDateString();
  return allocations.reduce(
    (sum, item) => sum + (item.issuedAt && new Date(item.issuedAt).toDateString() === day ? item.total : 0),
    0,
  );
}

// The node can be running without reaching the network. A relay link that drops can need
// two tries, 15 seconds apart, and a slow answer to come back, so only a longer gap counts
// as offline.
export const OFFLINE_AFTER_MS = 45_000;

// Online means the relay is linked. The relay is where computers find each other, so without
// it this computer is cut off from most of the network, however many peers it still has
// linked. A linked peer is enough only on a network that has no relay.
export function networkReachable(
  info: Pick<NetworkInfo, "relay_configured" | "relay_connected"> | null | undefined,
  peers: number,
) {
  if (!info) return false;
  return info.relay_configured ? info.relay_connected : peers > 0;
}

export function readoutFor(s: ReadoutState) {
  if (!s.native)
    return {
      phase: "Browser preview",
      title: "Welcome to WHY.",
      text: "Open the desktop app to check receipts or review public code.",
    };
  if (s.status === "error")
    return {
      phase: "Connection error",
      title: "Check your connection",
      text: "Open the network status for more information.",
    };
  if (s.status === "starting")
    return {
      phase: "Connecting",
      title: "Welcome to WHY.",
      text: "Starting the node and checking for local models.",
    };
  if (s.worker && s.held && !s.reviewing)
    return {
      phase: "Worker on",
      title: "Worker is waiting",
      text:
        s.held.toLocaleString() +
        " of your reviews are waiting for another computer to check them.\nWHY will start new reviews after that.",
    };
  if (s.reviewing || (s.worker && s.finished)) {
    const phase = s.reviewing ? (s.worker ? "Reviewing code" : "Finishing review") : "Model run complete";
    return {
      phase,
      title: s.campaign || "Code review",
      text: s.scope || s.phase || "Review details",
      percent: s.progress,
      progressLabel: "Code review progress",
    };
  }
  if (s.offline)
    return {
      phase: "Offline",
      title: "Can’t reach the network",
      text: "WHY keeps trying by itself. Your computer will check new receipts once it reconnects.",
    };
  if (s.worker) {
    if (!s.hasModel && s.findingModels)
      return {
        phase: "Worker on",
        title: "Checking for models",
        text: "WHY is asking your local AI provider which models it has. Automatic receipt checks stay on.",
      };
    if (!s.hasModel)
      return {
        phase: "Worker waiting",
        title: "Choose a model",
        text: "Open your local AI provider and load a model. Automatic receipt checks stay on.",
      };
    if (s.pausedUntil)
      return {
        phase: "Worker paused",
        title: "Taking a break",
        text:
          "Three reviews in a row did not work out. " + (s.lastRunError ?? "") +
          "\nWHY tries again at " +
          new Date(s.pausedUntil).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" }) +
          ". Your computer keeps checking receipts.",
      };
    if (s.lastRunError)
      return {
        phase: "Worker on",
        title: "Last review failed",
        text: s.lastRunError + "\nWHY will try other work, or this review again later.",
      };
    return {
      phase: "Worker on",
      title: "Ready for work",
      text: "Your computer will start the next review by itself.\nIt keeps checking receipts too.",
    };
  }
  if (s.total && s.waiting) {
    return {
      phase: "Automatic checks on",
      title: "Checking receipts",
      text: s.verified.toLocaleString() + " of " + s.total.toLocaleString() + " network receipts verified",
      receipts: true,
    };
  }
  if (!s.checks && s.participated)
    return {
      phase: "Automatic checks on",
      title: "Ready for work",
      text: "Your computer will keep checking new receipts.\nStart the worker to review code again.",
    };
  if (!s.checks && s.returning)
    return {
      phase: "Automatic checks on",
      title: "Ready for work",
      text: "No new receipts yet today.\nYour computer will check the next one by itself.",
    };
  if (!s.checks)
    return {
      phase: "Automatic checks on",
      title: "Welcome to WHY.",
      text: "Your computer checks receipts for code reviews.\nJust leave WHY open to keep helping.",
    };
  return {
    phase: "Automatic checks on",
    title: "On the job",
    text:
      "Your computer has checked " +
      s.checks.toLocaleString() +
      (s.checks === 1 ? " receipt" : " receipts") +
      " today.\nIt’s ready for the next one.",
  };
}

const Scale = memo(function Scale({ value, label }: { value: number; label: string }) {
  return (
    <div
      className="scale"
      role="progressbar"
      aria-label={label}
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={value}
    >
      {Array.from({ length: 101 }, (_, i) => (
        <span
          key={i}
          className={`tick ${i % 10 === 0 ? "big" : i % 5 === 0 ? "mid" : ""} ${i <= value ? "lit" : ""}`}
          style={{ left: i + "%" }}
        >
          {i % 10 === 0 && <b>{i}</b>}
        </span>
      ))}
      <span className="pointer" style={{ left: value + "%" }} />
    </div>
  );
});

interface ReadoutProps {
  state: ReadoutState;
  // The balance, unless a review's percentage has its place.
  balance: (tight: boolean) => ReactNode;
  rated: boolean;
  details: ReactNode;
}

// Headlines longer than this need the room that a full-size balance takes.
const LONG_TITLE = 18;

export function Readout({ state, balance, rated, details }: ReadoutProps) {
  const { phase, title, text, percent, progressLabel, receipts } = readoutFor(state);
  const progress = percent == null ? null : Math.max(0, Math.min(100, Math.round(percent)));
  return (
    <section className={"display" + (progress === null ? " standby" : "")} aria-label="Live status">
      <div className="readout">
        <div className="focus">
          <div className="eyebrow">
            <span className="wave" aria-hidden="true">
              <i />
              <i />
              <i />
              <i />
              <i />
            </span>
            {phase}
          </div>
          <h1 title={title}>{title}</h1>
          {progress === null && !receipts ? (
            <p className="intro">{text}</p>
          ) : (
            <Info
              className="path"
              label={receipts ? "Receipt checks" : "Review details"}
              trigger={
                <>
                  <span>{text}</span>
                  <ChevronRight size={16} />
                </>
              }
            >
              {details}
            </Info>
          )}
        </div>
        {progress === null ? (
          balance(title.length > LONG_TITLE)
        ) : (
          <div className="percentage" aria-hidden="true">
            {progress}
            <span>%</span>
          </div>
        )}
      </div>
      {progress !== null && <Scale value={progress} label={progressLabel!} />}
      {rated && (
        <small className="fine-print">*{CREDIT_RATE}. Final redeem ratio subject to change.</small>
      )}
    </section>
  );
}
