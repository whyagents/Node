import type { LocalModelList } from "@/types";

// Local servers list every model they hold, including ones that turn text into numbers, rank it,
// draw or speak. Newer servers say which models can chat. For older ones the name has to do.
const NO_CHAT = /embed|minilm|mpnet|rerank|paraphrase|(^|[^a-z0-9])(bge|gte|e5|clip|whisper|tts)([^a-z0-9]|$)/i;
// These do chat, but only to judge whether a text is safe or to read text from a picture.
const OTHER_JOB = /shieldgemma|guard|(^|[^a-z0-9])ocr|ocr([^a-z0-9]|$)/i;

export function canReview(model: string, canChat?: boolean) {
  return (canChat ?? !NO_CHAT.test(model)) && !OTHER_JOB.test(model);
}

export function forReview(listing: LocalModelList): LocalModelList {
  const usable = (model: string) => canReview(model, listing.canChat?.[model]);
  return {
    ...listing,
    models: listing.models.filter(usable),
    unusable: listing.models.filter((model) => !usable(model)),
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
    return models[saved.provider] ? { provider: saved.provider, models } : null;
  } catch {
    return null;
  }
}

export function saveModelChoice(
  open: OpenStorage,
  current: ModelChoice | null,
  provider: string,
  model: string,
): ModelChoice {
  const next = { provider, models: { ...current?.models, [provider]: model } };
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
