import { type CSSProperties, type ReactNode, useEffect, useRef, useState } from "react";
import { ChevronRight } from "lucide-react";
import { Details, Item } from "./layout/Details";
import { balanceWidth, CREDIT_RATE, formatBalance, type OfficialCount, shownBalance } from "@/lib/balance";

// How long "+$0.00004" stays before the pill shows the day's total again.
const GAIN_MS = 2400;

// Animations stand still in a hidden window, so nothing there may wait for one to appear.
const onScreen = () => !document.hidden;

// Credits that arrived just now. Reading the ledger for the first time is not a gain.
// Kept above the balance, which changes its place when a review starts or ends.
export function useGain(credits: number | null) {
  const last = useRef(credits);
  const [gain, setGain] = useState({ credits: 0, count: 0 });
  useEffect(() => {
    const before = last.current;
    last.current = credits;
    if (before === null || credits === null || credits <= before || !onScreen()) {
      setGain((gain) => (gain.credits ? { ...gain, credits: 0 } : gain));
      return;
    }
    // Credits that follow while the last gain still shows are added to it.
    setGain((gain) => ({ credits: gain.credits + credits - before, count: gain.count + 1 }));
    const timer = window.setTimeout(() => setGain((gain) => ({ ...gain, credits: 0 })), GAIN_MS);
    return () => window.clearTimeout(timer);
  }, [credits]);
  return gain;
}

// A digit that changes rolls: the old one leaves upwards and the new one follows it in.
function Digit({ char, order }: { char: string; order: number }) {
  const [rises] = useState(onScreen);
  const [shown, setShown] = useState({ char, before: "" });
  if (shown.char !== char) setShown({ char, before: onScreen() ? shown.char : "" });
  return (
    <span className={"digit" + (rises ? " rise" : "") + (shown.before ? " roll" : "")} style={{ "--i": order } as CSSProperties}>
      <i key={shown.char} onAnimationEnd={() => setShown({ char: shown.char, before: "" })}>
        {shown.char}
      </i>
      {shown.before && <i className="out">{shown.before}</i>}
    </span>
  );
}

function Amount({ credits }: { credits: number }) {
  const shown = shownBalance(credits);
  const digits = shown.slice(1);
  return (
    <span className="amount" style={{ "--em": balanceWidth(shown) } as CSSProperties}>
      <span className="sign">$</span>
      {/* Counted from the right, so digits keep their place when the amount gets longer. */}
      <span>
        {[...digits].map((char, i) => (
          <Digit key={digits.length - i} char={char} order={i} />
        ))}
      </span>
      <sup>*</sup>
    </span>
  );
}

interface BalanceProps {
  // Verified credits. Null until the ledger is read, so nobody sees a false zero.
  credits: number | null;
  official: OfficialCount;
  today: number;
  gain: ReturnType<typeof useGain>;
  open: boolean;
  onOpen: () => void;
  // Tells the open panel where the balance is now.
  place: (button: HTMLButtonElement | null) => void;
  // Among the controls at the top, while a review's percentage has the main place.
  small?: boolean;
  // Leaves more room for a long headline.
  tight?: boolean;
}

export function Balance({ credits, official, today, gain, open, onOpen, place, small, tight }: BalanceProps) {
  const earning = gain.credits > 0;
  const chip = earning && (
    <span className="gain" key={gain.count}>
      +{formatBalance(gain.credits)}
    </span>
  );
  const amount = credits === null ? <span className="amount none">—</span> : <Amount credits={credits} />;
  const [tone, note] =
    credits === null
      ? ["", "Not loaded yet"]
      : credits === 0
        ? ["first", "First credits land here"]
        : today > 0
          ? ["up", `+${formatBalance(today)} today`]
          : ["", "Nothing earned yet today"];
  const counted = official ? shownBalance(official.credits) : "not available";
  return (
    <button
      type="button"
      ref={place}
      className={(small ? "purse" : "balance") + (tight ? " tight" : "") + (earning ? " earning" : "")}
      title="Balance"
      aria-label={`Estimated balance${credits === null ? "" : " " + shownBalance(credits)}. Official ${counted}. ${note}`}
      aria-haspopup="dialog"
      aria-expanded={open}
      onClick={onOpen}
    >
      <span className="field">
        {small ? "Estimate" : "Estimated balance"} {!small && <ChevronRight size={14} />}
      </span>
      {amount}
      {small ? (
        chip
      ) : (
        <span className={"today " + tone}>
          <span>{note}</span>
          {chip}
        </span>
      )}
      {!small && (
        <span className="official">
          Official <b>{official ? counted : "—"}</b>
        </span>
      )}
    </button>
  );
}

interface BalancePanelProps {
  credits: number | null;
  official: OfficialCount;
  today: number;
  children?: ReactNode;
  anchor: HTMLElement;
  onDismiss: () => void;
}

export function BalancePanel({ credits, official, today, children, anchor, onDismiss }: BalancePanelProps) {
  return (
    <Details label="Balance" anchor={anchor} onDismiss={onDismiss}>
      <Item name="Official credits">{official ? official.credits.toLocaleString() : "Not available"}</Item>
      {!!official?.onHold && <Item name="On hold for a week">{official.onHold.toLocaleString()}</Item>}
      {!!official?.failed && <Item name="Answers that failed a second look">{official.failed.toLocaleString()}</Item>}
      <Item name="Estimated credits">{credits === null ? "Not loaded" : credits.toLocaleString()}</Item>
      {credits !== null && <Item name="Earned today">{today.toLocaleString()}</Item>}
      <Item name="Rate">{CREDIT_RATE}</Item>
      <p>
        The estimate is this computer’s own. The official count comes from the WHY record keeper, and this app checks its
        signature. It pays each job once, and only for a real review. Credits can’t be redeemed yet. Final redeem ratio
        subject to change.
      </p>
      {children}
    </Details>
  );
}
