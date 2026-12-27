// A stand-in record keeper for the tests: same pages, same seals, own keys.
import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { createServer } from "node:http";
import { sorted } from "../../keeper/record.mjs";

const LETTERS = "123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const sha256 = (text) => "sha256:" + createHash("sha256").update(text).digest("hex");

/// A computer with a key that is the same in every run.
export function computer(name) {
  const seed = createHash("sha256").update(name).digest();
  const der = Buffer.concat([Buffer.from("302e020100300506032b657004220420", "hex"), seed]);
  const key = createPrivateKey({ key: der, format: "der", type: "pkcs8" });
  const raw = createPublicKey(key).export({ format: "der", type: "spki" }).subarray(-32);
  let number = BigInt("0x002408011220" + raw.toString("hex"));
  let id = "";
  for (; number; number /= 58n) id = LETTERS[Number(number % 58n)] + id;
  const signed = (record) => ({
    ...record,
    signature: sign(null, Buffer.from(JSON.stringify(sorted(record))), key).toString("base64url"),
  });
  return { id: `urn:libp2p:1${id}`, signed };
}

export class Keeper {
  payments = [];
  wallets = [];
  me = computer("the keeper");
  asOf = 0;

  pay(worker, credits, paidMs, checker = computer("a checker"), like = this.payments.length + 1) {
    const seq = this.payments.length + 1;
    const previous = this.payments.at(-1)?.seal ?? "start";
    const [job, result, check] = ["job", "result", "check"].map((name) => sha256(`${name} ${like}`));
    const row = { seq, job, result, check, worker: worker.id, workerCredits: credits, checker: checker.id, checkerCredits: 40, paidMs, previous };
    const seal = sha256(JSON.stringify([previous, job, result, check, [row.worker, credits], [row.checker, 40], paidMs]));
    this.payments.push({ ...row, seal });
  }

  link(owner, address, receivedMs, signer = owner, other = {}) {
    const record = signer.signed({ profile: "why.wallet-link/1", network: "why-mainnet-v1", computer: owner.id, address, ...other });
    const previous = this.wallets.at(-1)?.seal ?? "start";
    const seal = sha256(JSON.stringify([previous, owner.id, address, receivedMs, record.signature]));
    this.wallets.push({ seq: this.wallets.length + 1, computer: owner.id, address, receivedMs, record, previous, seal });
  }

  count() {
    const credits = new Map();
    for (const p of this.payments) {
      credits.set(p.worker, (credits.get(p.worker) ?? 0) + p.workerCredits);
      credits.set(p.checker, (credits.get(p.checker) ?? 0) + p.checkerCredits);
    }
    return this.me.signed({
      network: "why-mainnet-v1",
      asOf: new Date(this.asOf).toISOString(),
      countBegan: "2027-01-01T00:00:00.000Z",
      jobsPaid: this.payments.length,
      totalCredits: [...credits.values()].reduce((a, b) => a + b, 0),
      lastSeal: this.payments.at(-1)?.seal ?? "start",
      walletsNamed: this.wallets.length,
      lastWalletSeal: this.wallets.at(-1)?.seal ?? "start",
      computers: [...credits].map(([id, sum]) => ({ computer: id, credits: sum })),
    });
  }

  async open() {
    this.server = createServer((request, response) => {
      const { pathname, searchParams } = new URL(request.url, "http://localhost");
      const rows = { "/payments": this.payments, "/wallets": this.wallets }[pathname];
      const after = Number(searchParams.get("after"));
      response.end(JSON.stringify(rows ? rows.filter((r) => r.seq > after).slice(0, 7) : this.count()));
    });
    await new Promise((ready) => this.server.listen(0, "127.0.0.1", ready));
    this.url = `http://127.0.0.1:${this.server.address().port}/`;
    return this;
  }

  close() {
    this.server.close();
  }
}
