import { type FormEvent, useEffect, useRef, useState } from "react";
import { Item } from "./layout/Details";

export type Wallet = { address: string | null; onRecord: boolean; refused: string | null };

interface WalletFieldProps {
  // Null while token payouts are switched off; then nothing is shown.
  read: () => Promise<Wallet | null>;
  // The address with its checksum, or what is wrong with it.
  check: (address: string) => Promise<string>;
  name: (address: string) => Promise<Wallet>;
}

// In groups of four, the way people compare two long numbers.
const inGroups = (address: string) => address.replace("0x", "0x ").replace(/(\w{4})(?=\w)/g, "$1 ");

export function WalletField({ read, check, name }: WalletFieldProps) {
  const [wallet, setWallet] = useState<Wallet | null>(null);
  const [typed, setTyped] = useState("");
  // The checked address the person is asked about.
  const [asked, setAsked] = useState("");
  const [problem, setProblem] = useState("");
  const saves = useRef(0);
  const checks = useRef(0);
  useEffect(() => {
    const load = () => {
      // What was asked before a new address was saved is out of date.
      const before = saves.current;
      const show = (now: Wallet | null) => before === saves.current && setWallet(now);
      return read().then(show, (error) => console.warn("Wallet address not available", error));
    };
    void load();
    // The record keeper's answer arrives while the panel is open.
    const timer = setInterval(load, 5000);
    return () => clearInterval(timer);
  }, []);
  if (!wallet) return null;

  async function save(event: FormEvent) {
    event.preventDefault();
    setProblem("");
    try {
      if (!asked) {
        const mine = ++checks.current;
        const checked = await check(typed);
        // Something else was typed meanwhile: that is what will be asked about.
        if (mine === checks.current) setAsked(checked);
        return;
      }
      const saved = await name(asked);
      saves.current++;
      setWallet(saved);
      setTyped("");
    } catch (error) {
      setProblem(String(error));
    }
    setAsked("");
  }

  return (
    <section className="wallet" aria-label="Wallet">
      <Item name="Wallet">{wallet.onRecord ? "On the official record" : wallet.address ? "Saved" : "None yet"}</Item>
      {wallet.address && <code>{inGroups(wallet.address)}</code>}
      {wallet.onRecord ? (
        <p>This computer’s tokens go to this address. It stays, and everybody can see it.</p>
      ) : (
        <>
          {wallet.address && (
            <p>
              {wallet.refused === "no official payment yet"
                ? "It goes on the official record with this computer’s first official credits for a review."
                : wallet.refused
                  ? `The WHY record keeper did not take it: ${wallet.refused}.`
                  : "It is on its way to the WHY record keeper."}
            </p>
          )}
          <form onSubmit={save}>
            {asked ? (
              <>
                <code>{inGroups(asked)}</code>
                <p role="alert">
                  Is every character right, and is this your own wallet? Once it is on the official record it can’t be
                  changed, and tokens sent to a wrong address can’t be brought back.
                </p>
                <div className="choices">
                  <button type="submit">Yes, use this address</button>
                  <button type="button" onClick={() => setAsked("")}>
                    Go back
                  </button>
                </div>
              </>
            ) : (
              <>
                <input
                  aria-label="Ethereum address"
                  autoComplete="off"
                  onChange={(event) => {
                    checks.current++;
                    setTyped(event.target.value);
                  }}
                  placeholder="Your Ethereum address, 0x…"
                  spellCheck={false}
                  value={typed}
                />
                <button type="submit" disabled={!typed.trim()}>
                  {wallet.address ? "Change" : "Continue"}
                </button>
                <p>
                  A week without an address on record earns no tokens. The address is public. Never type a password or
                  recovery words here.
                </p>
              </>
            )}
          </form>
          {problem && <p role="alert">{problem}</p>}
        </>
      )}
    </section>
  );
}
