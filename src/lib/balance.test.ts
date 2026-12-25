import { describe, expect, it } from "vitest";
import { CREDIT_RATE, formatBalance } from "./balance";

describe("the balance", () => {
  it("counts one credit as $0.00001 without rounding", () => {
    expect(CREDIT_RATE).toBe("1 credit = $0.00001");
    expect(formatBalance(0)).toBe("$0.00000");
    expect(formatBalance(1)).toBe("$0.00001");
    expect(formatBalance(145_612)).toBe("$1.45612");
    expect(formatBalance(123_456_789)).toBe("$1,234.56789");
  });
});
