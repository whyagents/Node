import { type CSSProperties, memo, type ReactNode } from "react";
import { ChevronRight } from "lucide-react";
import { Info, Item } from "./layout/Details";
import { CREDIT_RATE, formatBalance } from "@/lib/balance";
import type { CreditAllocation, NodeStatus } from "@/types";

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
}

// Receipts this node verified on the current local day. The credit records are the
// complete list: the node verifies in the background, where the screen sees no event.
export function checksToday(allocations: CreditAllocation[], now = new Date()) {
  const day = now.toDateString();
  return allocations.filter(
    (item) => (item.buckets?.verification ?? 0) > 0 && item.issuedAt && new Date(item.issuedAt).toDateString() === day,
  ).length;
}

// The node can be running without reaching anyone. Relay links drop and return within
// seconds, so only a longer gap counts as offline.
export const OFFLINE_AFTER_MS = 20_000;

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
    if (s.lastRunError)
      return {
        phase: "Worker on",
        title: "Last review failed",
        text: s.lastRunError + "\nWHY will try other work, or this review again later.",
      };
    return {
      phase: "Worker on",
      title: "Waiting for work",
      text: "WHY will start the next available review automatically. Receipt checks are on.",
    };
  }
  if (s.total && s.waiting) {
    return {
      phase: "Automatic checks on",
      title: "Checking receipts",
      text: s.verified.toLocaleString() + " of " + s.total.toLocaleString() + " network receipts verified",
      percent: Math.min(s.progress, 99),
      progressLabel: "Network receipts verified",
    };
  }
  if (!s.checks && s.participated)
    return {
      phase: "Automatic checks on",
      title: "Worker off",
      text: "Your computer will keep checking new receipts. Start the worker to review code again.",
    };
  if (!s.checks && s.returning)
    return {
      phase: "Automatic checks on",
      title: "Checks up to date",
      text: "No new receipts yet today.\nWHY will check them automatically.",
    };
  if (!s.checks)
    return {
      phase: "Automatic checks on",
      title: "Welcome to WHY.",
      text: "Your computer checks receipts for code reviews.\nJust leave WHY open to keep helping.",
    };
  return {
    phase: "Automatic checks on",
    title: s.checks === 1 ? "First check today" : "Checks up to date",
    text:
      "This computer has checked " +
      s.checks.toLocaleString() +
      (s.checks === 1 ? " receipt" : " receipts") +
      " today.\nWHY will check new receipts automatically.",
  };
}

const Dial = memo(function Dial() {
  return (
    <svg className="dial" viewBox="-120 -120 240 240" fill="none" aria-hidden="true">
      {Array.from({ length: 144 }, (_, i) => {
        const major = i % 12 === 0,
          mid = i % 3 === 0;
        return (
          <path
            key={i}
            transform={`rotate(${i * 2.5})`}
            d={`M0 -112V-${major ? 91 : mid ? 98 : 103}`}
            stroke={major ? "var(--instrument)" : mid ? "var(--mid)" : "var(--tick)"}
            strokeWidth={major ? 1.75 : 1}
          />
        );
      })}
      <circle r="84" stroke="var(--line)" strokeWidth=".9" />
    </svg>
  );
});

// Verified credits in dollars. A dash until the ledger is read, so nobody sees a false zero.
function Balance({ credits }: { credits: number | null }) {
  const amount = credits === null ? "—" : formatBalance(credits);
  return (
    <Info
      className="balance"
      label="Balance"
      trigger={
        <>
          <Dial />
          <span className="worth" style={{ "--chars": Math.max(8, amount.length) } as CSSProperties}>
            <span className="field">
              Balance <ChevronRight size={14} />
            </span>
            <span className="amount">
              {amount}
              {credits !== null && <sup>*</sup>}
            </span>
          </span>
        </>
      }
    >
      <Item name="Verified credits">{credits === null ? "Not loaded" : credits.toLocaleString()}</Item>
      <Item name="Rate">{CREDIT_RATE}</Item>
      <p>Credits can’t be redeemed yet. Final redeem ratio subject to change.</p>
    </Info>
  );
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

export function Readout({ state, credits, details }: { state: ReadoutState; credits: number | null; details: ReactNode }) {
  const { phase, title, text, percent, progressLabel } = readoutFor(state);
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
          {progress === null ? (
            <p className="intro">{text}</p>
          ) : (
            <Info
              className="path"
              label={state.reviewing || state.finished ? "Review details" : "Receipt checks"}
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
          <Balance credits={credits} />
        ) : (
          <div className="percentage" aria-hidden="true">
            {progress}
            <span>%</span>
          </div>
        )}
      </div>
      {progress !== null && <Scale value={progress} label={progressLabel!} />}
      {progress === null && credits !== null && (
        <small className="fine-print">*{CREDIT_RATE}. Final redeem ratio subject to change.</small>
      )}
    </section>
  );
}
