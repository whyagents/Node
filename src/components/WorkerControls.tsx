import { type ReactNode, useEffect, useRef, useState } from "react";
import { ArrowRight, ChevronDown, Cpu, Play, RefreshCw, ShieldCheck, Square, X } from "lucide-react";
import type { LocalModelList } from "@/types";

interface Props {
  native: boolean;
  online: boolean;
  enabled: boolean;
  finishing: boolean;
  model: string;
  // The model chosen earlier, while the provider does not offer it and another one stands in.
  missing: string;
  provider: string;
  listing: LocalModelList | null;
  onProvider: (provider: string) => void;
  // Someone looked at other providers and left without choosing. Goes back to this one.
  onCancel: (provider: string) => void;
  onModel: (model: string) => void;
  onConfirm: () => void;
  onCheck: () => Promise<unknown>;
  onStart: () => Promise<void>;
  onStop: () => void;
  children: ReactNode;
}

// The controls use the metrics row while choosing a model. A model selection
// alone never starts the worker.
export function WorkerControls(props: Props) {
  const { native, online, enabled, finishing, model, missing, provider, listing, onModel } = props;
  const [setup, setSetup] = useState(false);
  const [configured, setConfigured] = useState(enabled || finishing);
  const [checking, setChecking] = useState(false);
  const [error, setError] = useState("");
  const closeButton = useRef<HTMLButtonElement>(null);
  const action = useRef<HTMLButtonElement>(null);
  const models = listing?.provider === provider ? listing.models : [];
  const ready = models.includes(model);
  const unusable = listing?.provider === provider ? listing.unusable || [] : [];
  // The advice already covers a server that is not running. Anything the server itself answered is worth showing.
  const answered = listing && !listing.connected && !/not reachable/i.test(listing.message) ? listing.message : "";
  const first = !configured && !enabled && !finishing;
  const providerName = provider === "ollama" ? "Ollama" : "LM Studio";
  // The provider in use before someone looked at another one here.
  const inUse = useRef<string | null>(null);
  function close() {
    inUse.current = null;
    setSetup(false);
    action.current?.focus();
  }
  // Closing without a choice puts back what was in use.
  function cancel() {
    if (inUse.current && inUse.current !== provider) props.onCancel(inUse.current);
    close();
  }
  function pick(name: string) {
    inUse.current = null;
    onModel(name);
  }
  const onEscape = useRef(cancel);
  onEscape.current = cancel;
  useEffect(() => {
    if (!setup) return;
    closeButton.current?.focus();
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape" && !document.querySelector("dialog[open]")) onEscape.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [setup]);
  async function check() {
    setChecking(true);
    setError("");
    try {
      await props.onCheck();
    } catch {
      setError("Model discovery failed. Check the local server and try again.");
    } finally {
      setChecking(false);
    }
  }
  async function handleAction() {
    if (setup) {
      if (!ready) return check();
      if (enabled) props.onConfirm();
      else await props.onStart();
      setConfigured(true);
      close();
    } else if (enabled) props.onStop();
    else if (first || !ready) setSetup(true);
    else await props.onStart();
  }
  const choose = !setup && !enabled && (first || !ready);
  const stop = enabled && !setup;
  const disabled = !native || finishing || (checking && !stop && !ready) || (!online && !stop && (setup || !choose) && ready);
  return (
    <>
      {setup ? (
        <section className="options" aria-label="Worker setup">
          <div className="option-heading">
            <h2>
              {!native
                ? "Desktop app required"
                : ready
                  ? "Choose a local model"
                  : checking || !listing
                    ? "Checking for models…"
                    : unusable.length > 0
                      ? "No model that can review code"
                      : "No local model found"}
            </h2>
            <select
              aria-label="Provider"
              disabled={!native}
              value={provider}
              onChange={(e) => {
                setError("");
                inUse.current ??= provider;
                props.onProvider(e.target.value);
              }}
            >
              <option value="lmstudio">LM Studio</option>
              <option value="ollama">Ollama</option>
            </select>
            <button type="button" className="icon" ref={closeButton} aria-label="Close setup" onClick={cancel}>
              <X size={19} />
            </button>
          </div>
          {ready ? (
            models.length <= 3 ? (
              <div className="choices" role="radiogroup" aria-label="Local model">
                {models.map((name) => (
                  <label key={name} className="option" title={name}>
                    <input
                      type="radio"
                      name="model"
                      value={name}
                      checked={model === name}
                      onChange={() => pick(name)}
                      // Also when it is already selected: that turns a stand-in into the choice.
                      onClick={() => pick(name)}
                    />
                    <span className="stack">
                      <strong>{name}</strong>
                      <small>{providerName}</small>
                    </span>
                  </label>
                ))}
              </div>
            ) : (
              <select aria-label="Local model" value={missing ? "" : model} onChange={(e) => pick(e.target.value)}>
                {/* A line of its own, so that picking the stand-in itself is a change too. */}
                {missing && (
                  <option value="" disabled>
                    {model} (standing in for {missing})
                  </option>
                )}
                {models.map((name) => (
                  <option value={name} key={name}>
                    {name}
                  </option>
                ))}
              </select>
            )
          ) : (
            <p role="status">
              {error ||
                (unusable.length > 0
                  ? provider === "ollama"
                    ? "What Ollama has can’t write reviews. Install a chat model, then check again."
                    : "What LM Studio has can’t write reviews. Load a chat model, then check again."
                  : provider === "ollama"
                    ? "Open Ollama and install a chat model. Then check again or select LM Studio."
                    : "Load a chat model in LM Studio and start its local server. Then check again or select Ollama.")}
              {answered && <small title={answered}>{answered}</small>}
              {!answered && unusable.length > 0 && (
                <small title={unusable.join(", ")}>Found: {unusable.join(", ")}</small>
              )}
            </p>
          )}
        </section>
      ) : (
        props.children
      )}
      <footer>
        {setup ? (
          <div className="model guidance">
            <ShieldCheck size={24} />
            <span className="stack">
              <strong>{enabled ? "Changes apply to the next review" : "Reviews run on this computer"}</strong>
              <small title={missing}>
                {missing ? `${missing} is not available now.` : "Use a spare computer or an isolated virtual machine."}
              </small>
            </span>
          </div>
        ) : first ? (
          <div className="model">
            <Cpu size={25} />
            <span className="stack">
              <strong>
                AI worker <small>· &nbsp; Optional</small>
              </strong>
              <small>Review public code with a local AI model.</small>
            </span>
          </div>
        ) : (
          <button
            type="button"
            className="model"
            onClick={() => setSetup(true)}
            disabled={finishing}
            title="Choose a local model"
          >
            <Cpu size={25} />
            <span className="stack">
              <strong>{ready ? model : "Choose a local model"}</strong>
              <small title={missing}>
                {ready && missing ? `Standing in for ${missing}` : providerName}
              </small>
            </span>
            <ChevronDown size={16} />
          </button>
        )}
        <button
          ref={action}
          className="action"
          type="button"
          // The button changes its job after a click, so the second half of a double-click must not count.
          onClick={(event) => {
            if (event.detail < 2) void handleAction();
          }}
          disabled={disabled}
        >
          {!native ? (
            "Desktop only"
          ) : finishing ? (
            "Stopping…"
          ) : setup && !ready ? (
            <>
              <RefreshCw size={16} />
              {checking ? "Checking…" : "Check again"}
            </>
          ) : setup && enabled ? (
            "Done"
          ) : stop ? (
            <>
              <Square size={13} fill="currentColor" />
              Stop worker
            </>
          ) : choose ? (
            <>
              Set up worker
              <ArrowRight size={18} />
            </>
          ) : (
            <>
              <Play size={15} fill="currentColor" />
              Start worker
            </>
          )}
        </button>
      </footer>
    </>
  );
}
