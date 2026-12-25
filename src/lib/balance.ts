// The dollar figure shown for verified credits. Nothing in the app can redeem credits yet.
const CREDITS_PER_DOLLAR = 100_000;

const dollars = new Intl.NumberFormat("en-US", {
  style: "currency",
  currency: "USD",
  minimumFractionDigits: 5,
  maximumFractionDigits: 5,
});

export const CREDIT_RATE = `1 credit = ${dollars.format(1 / CREDITS_PER_DOLLAR)}`;

// Five decimals, so every single credit shows and nothing is rounded away.
export function formatBalance(credits: number) {
  return dollars.format(credits / CREDITS_PER_DOLLAR);
}

// The amount as the screen draws it: "$" small, "1.45" large, "612" smaller again. The width, in
// units of the large size, lets a longer amount shrink to fit.
export function balanceParts(credits: number) {
  const text = formatBalance(credits).slice(1);
  const whole = text.slice(0, -3);
  const digits = whole.replace(/\D/g, "").length;
  const width = 1.15 + digits * 0.6 + (whole.length - digits) * 0.27;
  return { whole, tail: text.slice(-3), width: Math.max(3.22, width) };
}
