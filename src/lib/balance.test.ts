import { describe, expect, it } from "vitest";
import { balanceParts, CREDIT_RATE, formatBalance } from "./balance";

describe("the balance", () => {
  it("counts one credit as $0.00001 without rounding", () => {
    expect(CREDIT_RATE).toBe("1 credit = $0.00001");
    expect(formatBalance(0)).toBe("$0.00000");
    expect(formatBalance(1)).toBe("$0.00001");
    expect(formatBalance(145_612)).toBe("$1.45612");
    expect(formatBalance(123_456_789)).toBe("$1,234.56789");
  });
  it("splits the amount for the screen and leaves longer ones more room", () => {
    expect(balanceParts(145612)).toMatchObject({ whole: "1.45", tail: "612" });
    expect(balanceParts(0)).toMatchObject({ whole: "0.00", tail: "000" });
    expect(balanceParts(1234567890)).toMatchObject({ whole: "12,345.67", tail: "890" });
    expect(balanceParts(1234567890).width).toBeGreaterThan(balanceParts(145612).width);
    for (const credits of [0, 7, 145612, 99999999, 1234567890])
      expect("$" + balanceParts(credits).whole + balanceParts(credits).tail).toBe(formatBalance(credits));
  });
});
