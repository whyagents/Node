import { expect, it } from "vitest";
import type { CampaignReportSnapshot } from "@/types";
import { listedReceipts } from "./receipts";

function snapshot(status: string, checked: string[]) {
  return {
    workUnits: [{ workUnitId: "unit", status }],
    contributions: ["first", "second"].map((contributionId) => ({ contributionId, workUnitId: "unit" })),
    verifications: checked.map((targetContributionId) => ({ targetContributionId })),
  } as unknown as CampaignReportSnapshot;
}
const listed = (status: string, checked: string[]) =>
  listedReceipts(snapshot(status, checked)).map((item) => item.contributionId);

it("lists receipts that wait for a check", () => {
  expect(listed("submitted", [])).toEqual(["first", "second"]);
});

it("leaves out a receipt whose work another receipt has settled", () => {
  expect(listed("accepted", ["second"])).toEqual(["second"]);
  expect(listed("rejected", ["first"])).toEqual(["first"]);
});

it("keeps a checked receipt whatever its work unit says", () => {
  expect(listed("open", ["first", "second"])).toEqual(["first", "second"]);
});
