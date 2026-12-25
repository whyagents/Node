import type { LocalModelList } from "@/types";

// Local servers list every model they hold, including ones that turn text into numbers,
// rank it or transcribe speech. Those cannot write a review.
const CANNOT_REVIEW = /embed|minilm|rerank|paraphrase|\b(bge|gte|e5|clip|whisper|tts)\b/i;

export function canReview(model: string) {
  return !CANNOT_REVIEW.test(model);
}

export function forReview(listing: LocalModelList): LocalModelList {
  return {
    ...listing,
    models: listing.models.filter(canReview),
    unusable: listing.models.filter((model) => !canReview(model)),
  };
}

// The provider and the model last chosen for each provider, kept across restarts.
export interface ModelChoice {
  provider: string;
  models: Record<string, string>;
}

const CHOICE_KEY = "why.node.model";

// Opening the storage can fail by itself, so it is opened inside the try blocks below.
type OpenStorage = () => Pick<Storage, "getItem" | "setItem">;

export function readModelChoice(open: OpenStorage, providers: readonly string[]): ModelChoice | null {
  try {
    const saved = JSON.parse(open().getItem(CHOICE_KEY) || "null");
    if (!saved || !providers.includes(saved.provider)) return null;
    const models: Record<string, string> = {};
    for (const provider of providers) {
      const model = saved.models?.[provider];
      if (typeof model === "string" && model) models[provider] = model;
    }
    return { provider: saved.provider, models };
  } catch {
    return null;
  }
}

export function saveModelChoice(
  open: OpenStorage,
  current: ModelChoice | null,
  provider: string,
  model?: string,
): ModelChoice {
  const next = { provider, models: { ...current?.models, ...(model ? { [provider]: model } : {}) } };
  try {
    open().setItem(CHOICE_KEY, JSON.stringify(next));
  } catch {
    /* Keep this session usable if storage is unavailable. */
  }
  return next;
}

// A saved model wins whenever the server offers it. Without it the current one stays.
export function pickModel(available: string[], saved: string | undefined, current: string) {
  if (saved && available.includes(saved)) return saved;
  if (current && available.includes(current)) return current;
  return available[0] || "";
}
