// The dollar figure shown for verified credits. Nothing in the app can redeem credits yet.
const CREDITS_PER_DOLLAR = 100_000;

const dollars = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  minimumFractionDigits: 5,
  maximumFractionDigits: 5,
});

const cents = new Intl.NumberFormat("en-US", { style: "currency", currency: "USD" });

export const CREDIT_RATE = `1 credit = ${dollars.format(1 / CREDITS_PER_DOLLAR)}`;

// Five decimals, so every single credit shows and nothing is rounded away.
export function formatBalance(credits: number) {
  return dollars.format(credits / CREDITS_PER_DOLLAR);
}

// The amount on the main screen: dollars and cents, never rounded up. Below one cent it shows every
// decimal, because "$0.00" would hide the first credits someone earns.
export function shownBalance(credits: number) {
  if (credits > 0 && credits < CREDITS_PER_DOLLAR / 100) return formatBalance(credits);
  return cents.format(Math.floor((credits * 100) / CREDITS_PER_DOLLAR) / 100);
}

// This computer's figures on the official count. Null while it could not be read or checked.
// Pay for a job is held for a week, in case a re-check finds something.
export type OfficialCount = { credits: number; onHold: number; failed: number; asOf: string } | null;

// The width of the shown amount in units of its size, so that a longer one can shrink to fit.
export function balanceWidth(shown: string) {
  const digits = shown.replace(/\D/g, "").length;
  return Math.max(3.22, 0.47 + digits * 0.6 + (shown.length - 1 - digits) * 0.27);
}
