import { describe, expect, it } from "vitest";
import { balanceWidth, CREDIT_RATE, formatBalance, shownBalance } from "./balance";

describe("the balance", () => {
  it("counts one credit as $0.00001 without rounding", () => {
    expect(CREDIT_RATE).toBe("1 credit = $0.00001");
    expect(formatBalance(0)).toBe("$0.00000");
    expect(formatBalance(1)).toBe("$0.00001");
    expect(formatBalance(145_612)).toBe("$1.45612");
    expect(formatBalance(123_456_789)).toBe("$1,234.56789");
  });
  it("shows dollars and cents, and never more than there is", () => {
    expect(shownBalance(0)).toBe("$0.00");
    expect(shownBalance(1000)).toBe("$0.01");
    expect(shownBalance(145_612)).toBe("$1.45");
    expect(shownBalance(145_999)).toBe("$1.45");
    expect(shownBalance(1_234_567_890)).toBe("$12,345.67");
    for (let credits = 1000; credits < 400_000; credits += 1000)
      expect(shownBalance(credits)).toBe("$" + (credits / 100_000).toFixed(2));
  });
  it("shows the first credits, which are less than a cent", () => {
    expect(shownBalance(40)).toBe("$0.00040");
    expect(shownBalance(999)).toBe("$0.00999");
  });
  it("leaves longer amounts more room", () => {
    expect(balanceWidth("$1.45")).toBe(balanceWidth("$0.00"));
    expect(balanceWidth("$12,345.67")).toBeGreaterThan(balanceWidth("$1.45"));
  });
});
