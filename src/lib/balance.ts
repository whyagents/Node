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
