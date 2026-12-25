import { describe, expect, it } from "vitest";
import { canReview, forReview, pickModel, readModelChoice, saveModelChoice } from "./localModels";

const PROVIDERS = ["lmstudio", "ollama"];
function memory(initial?: string) {
  const data = new Map<string, string>(initial === undefined ? [] : [["why.node.model", initial]]);
  const storage = {
    getItem: (key: string) => data.get(key) ?? null,
    setItem: (key: string, value: string) => void data.set(key, value),
  };
  return () => storage;
}

describe("models that can review code", () => {
  it("leaves out models that cannot write text", () => {
    for (const name of [
      "text-embedding-nomic-embed-text-v1.5",
      "nomic-embed-text:latest",
      "mxbai-embed-large",
      "snowflake-arctic-embed:335m",
      "granite-embedding:278m",
      "all-minilm:l6-v2",
      "bge-m3",
      "BAAI/bge-large-en",
      "gte-large",
      "multilingual-e5-large",
      "paraphrase-multilingual",
      "jina-reranker-v2",
      "whisper-large-v3",
      "all-mpnet-base-v2",
      "bge_m3",
      "llama-guard3:8b",
      "shieldgemma:2b",
      "deepseek-ocr",
    ])
      expect(canReview(name), name).toBe(false);
  });
  it("keeps chat and code models", () => {
    for (const name of [
      "gpt-oss:20b",
      "llama3.2:3b",
      "qwen3-coder:30b-a3b-q4_K_M",
      "zai-org/glm-4.7-flash",
      "glm-5.2:cloud",
      "gemma4:e2b",
      "phi4-mini:latest",
      "deepseek-r1:8b",
      "mistral-nemo",
      "codestral:22b",
      "google/gemma-3n-e4b",
    ])
      expect(canReview(name), name).toBe(true);
  });
  it("believes the server over the name", () => {
    expect(canReview("clef:latest", false)).toBe(false);
    expect(canReview("phonon:latest", false)).toBe(false);
    expect(canReview("embedded-coder:7b", true)).toBe(true);
    expect(canReview("llama-guard3:8b", true)).toBe(false);
  });
  it("splits a server's list and remembers what was left out", () => {
    const listing = forReview({
      provider: "lmstudio",
      providerLabel: "LM Studio",
      connected: true,
      models: ["a-decision-model", "text-embedding-nomic-embed-text-v1.5", "lm-a"],
      canChat: { "a-decision-model": false, "lm-a": true },
      message: "",
    });
    expect(listing.models).toEqual(["lm-a"]);
    expect(listing.unusable).toEqual(["a-decision-model", "text-embedding-nomic-embed-text-v1.5"]);
  });
});

describe("the chosen model", () => {
  it("comes back after a restart, one per provider", () => {
    const storage = memory();
    let choice = saveModelChoice(storage, null, "lmstudio", "lm-b");
    choice = saveModelChoice(storage, choice, "ollama", "ol-c");
    expect(readModelChoice(storage, PROVIDERS)).toEqual({
      provider: "ollama",
      models: { lmstudio: "lm-b", ollama: "ol-c" },
    });
    saveModelChoice(storage, choice, "lmstudio", "lm-a");
    expect(readModelChoice(storage, PROVIDERS)).toEqual({
      provider: "lmstudio",
      models: { lmstudio: "lm-a", ollama: "ol-c" },
    });
  });
  it("ignores missing, damaged or unknown saved values", () => {
    for (const value of [undefined, "", "{", "null", "7", "[]", '{"provider":"other"}'])
      expect(readModelChoice(memory(value), PROVIDERS)).toBeNull();
  });
  it("treats a provider without a model as no choice", () => {
    const read = (value: string) => readModelChoice(memory(value), PROVIDERS);
    expect(read('{"provider":"ollama","models":{"ollama":5}}')).toBeNull();
    expect(read('{"provider":"ollama","models":{"lmstudio":"lm-b"}}')).toBeNull();
  });
  it("keeps working when storage cannot be opened", () => {
    const broken = () => {
      throw new Error("no storage");
    };
    expect(readModelChoice(broken, PROVIDERS)).toBeNull();
    expect(saveModelChoice(broken, null, "ollama", "ol-a").models.ollama).toBe("ol-a");
  });
  it("prefers the saved model, then the current one, then the first", () => {
    expect(pickModel(["a", "b", "c"], "c", "b")).toBe("c");
    expect(pickModel(["a", "b"], "c", "b")).toBe("b");
    expect(pickModel(["a", "b"], undefined, "x")).toBe("a");
    expect(pickModel([], "c", "b")).toBe("");
  });
});
