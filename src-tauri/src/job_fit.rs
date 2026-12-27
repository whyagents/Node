//! Fits a review job to what the local AI can really read.
//!
//! A model server reads a fixed number of tokens, its context window, and drops
//! the rest without saying so. Ollama's default is 4,096 on most computers, while
//! a job used to be up to 50,000. What was left of it was mostly the answer
//! example, and small models handed that back as their review. So the app asks the
//! server for the window, changes nothing in the server's settings, and builds a
//! job that fits.

use serde_json::{json, Value};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex},
    time::Duration,
};

/// Assumed when a server does not say. It is the default of Ollama and LM Studio.
pub const SMALLEST_WINDOW: u32 = 4_096;
/// Cloud models read far more than the app ever sends.
const CLOUD_WINDOW: u32 = 256_000;
const MAX_ANSWER_TOKENS: u32 = 6_500;
/// Below this window a job uses the short rules and a few chosen files.
const FULL_JOB_WINDOW: u32 = 24_000;
/// Bytes per token, on the low side: code splits into more tokens than prose.
const BYTES_PER_TOKEN: usize = 3;
/// The system message and the chat template around the job.
const OVERHEAD_TOKENS: u32 = 128;

/// Windows lowered after an answer took too long, by model. For this session only.
static LOWERED: LazyLock<Mutex<HashMap<String, u32>>> = LazyLock::new(Default::default);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JobFit {
    pub window: u32,
    /// The server did not say its window, so the request has to name one.
    pub ask_for_window: bool,
    pub answer_tokens: u32,
}

impl JobFit {
    pub fn new(model: &str, reported: Option<u32>, thinks_first: bool) -> Self {
        let known = reported.filter(|window| *window >= 1_024);
        let lowered = LOWERED
            .lock()
            .ok()
            .and_then(|lowered| lowered.get(model).copied());
        let window = known
            .unwrap_or(SMALLEST_WINDOW)
            .min(lowered.unwrap_or(u32::MAX));
        // The answer shares the window with the job.
        let share = if thinks_first { window / 2 } else { window / 3 };
        Self {
            window,
            ask_for_window: known.is_none(),
            answer_tokens: share.min(MAX_ANSWER_TOKENS),
        }
    }

    pub fn cloud() -> Self {
        Self {
            window: CLOUD_WINDOW,
            ask_for_window: false,
            answer_tokens: MAX_ANSWER_TOKENS,
        }
    }

    pub fn prompt_bytes(&self) -> usize {
        (self.window - self.answer_tokens).saturating_sub(OVERHEAD_TOKENS) as usize
            * BYTES_PER_TOKEN
    }

    pub fn compact(&self) -> bool {
        self.window < FULL_JOB_WINDOW
    }

    /// The answer took too long: give this model smaller jobs from now on.
    /// False when they already are as small as they get.
    pub fn shrink(&self, model: &str) -> bool {
        if self.window <= SMALLEST_WINDOW {
            return false;
        }
        if let Ok(mut lowered) = LOWERED.lock() {
            lowered.insert(model.to_string(), (self.window / 4).max(SMALLEST_WINDOW));
        }
        true
    }
}

/// Load the model and ask Ollama how much of a job it will read.
pub async fn ollama_window(client: &reqwest::Client, endpoint: &str, model: &str) -> Option<u32> {
    // Without a prompt this only loads the model, with the owner's own settings.
    let _ = client
        .post(format!("{endpoint}/api/generate"))
        .timeout(Duration::from_secs(120))
        .json(&json!({ "model": model, "stream": false }))
        .send()
        .await;
    let running = get(client, &format!("{endpoint}/api/ps")).await?;
    let wanted = [model.to_string(), format!("{model}:latest")];
    running["models"]
        .as_array()?
        .iter()
        .find(|item| {
            [&item["name"], &item["model"]]
                .iter()
                .any(|name| name.as_str().is_some_and(|n| wanted.iter().any(|w| w == n)))
        })
        .and_then(|item| whole(&item["context_length"]))
}

/// `endpoint` is the OpenAI-compatible address, for example `http://localhost:1234/v1`.
pub async fn lmstudio_window(client: &reqwest::Client, endpoint: &str, model: &str) -> Option<u32> {
    let base = endpoint.trim_end_matches('/').trim_end_matches("/v1");
    for path in ["/api/v1/models", "/api/v0/models"] {
        if let Some(list) = get(client, &format!("{base}{path}")).await {
            if let Some(window) = lmstudio_loaded_window(&list, model) {
                return Some(window);
            }
        }
    }
    None
}

fn lmstudio_loaded_window(list: &Value, model: &str) -> Option<u32> {
    ["models", "data"]
        .iter()
        .filter_map(|key| list[*key].as_array())
        .flatten()
        .find_map(|item| {
            let instances = item["loaded_instances"].as_array();
            let named = item["key"] == model
                || item["id"] == model
                || instances.is_some_and(|all| all.iter().any(|one| one["id"] == model));
            if !named {
                return None;
            }
            whole(&item["loaded_context_length"]).or_else(|| {
                instances?
                    .iter()
                    .filter_map(|one| whole(&one["config"]["context_length"]))
                    .min()
            })
        })
}

async fn get(client: &reqwest::Client, url: &str) -> Option<Value> {
    let response = client
        .get(url)
        .timeout(Duration::from_secs(5))
        .send()
        .await
        .ok()?;
    response.json().await.ok()
}

fn whole(value: &Value) -> Option<u32> {
    value.as_u64().and_then(|n| u32::try_from(n).ok())
}

/// The start of `text` that fits in `max` bytes, cut between lines when it can be.
pub fn cut(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    match text[..end].rfind('\n') {
        Some(line) if line > end / 2 => &text[..line],
        _ => &text[..end],
    }
}

/// The review rules for a small window: the same demands as the audit skill v0.6.
pub const SHORT_RULES: &str = "# Your Task
You are one worker in a security review network. Do one small review of the code below. Another part of the network handles the rest.

Rules:
- Judge only the text supplied here. Do not guess about files you cannot see.
- Never claim you ran, tested or deployed anything.
- A finding needs a real defect in a file below. Name the file and the function.
- Before keeping a finding, check: is it already prevented, who can reach it, can it really happen, is it intended?
- If one of these is unclear, use status needs_reproduction. If it is prevented, drop it.
- Finding nothing is a good result. Then say what you checked.
- Code marked as cut continues beyond what you see.
";

/// What the answer must hold, in words. There is no filled-in example on purpose:
/// models with little room or skill copy an example instead of reviewing.
pub const ANSWER_RULES: &str = "
# Required Cognition Proof Output
Answer with exactly one JSON object and nothing around it. Write about the code above, in your own words. Fields:
- summaryMarkdown: a few sentences on what this code does, what you checked and what you concluded.
- findings: a list, empty when you found no defect. Each entry has id, title (the defect and where it is), severity (informational, low, medium, high or critical), status (candidate, non_reportable, invalid, needs_review or needs_reproduction), impact (who can reach it and what happens), evidence (a list naming file and function), reportable (always false). Optional: exploitPath, filePath, function, line, reproductionSteps.
- coverage: a list of what you checked, never empty. Each entry has area, status (completed, partial or blocked) and evidence (a list naming the files and functions you read).
- commands: a list of the reading steps you took, never empty.
Do not invent line numbers, files or findings.
";

/// The same shape as a JSON schema, for servers that can hold a model to it.
pub fn answer_schema() -> Value {
    let text = json!({ "type": "string" });
    let texts = json!({ "type": "array", "items": text, "minItems": 1, "maxItems": 5 });
    json!({
        "type": "object",
        "properties": {
            "summaryMarkdown": text,
            "coverage": { "type": "array", "minItems": 1, "maxItems": 6, "items": {
                "type": "object",
                "properties": {
                    "area": text,
                    "status": { "type": "string", "enum": ["completed", "partial", "blocked"] },
                    "evidence": texts,
                },
                "required": ["area", "status", "evidence"],
            }},
            "commands": texts,
            "findings": { "type": "array", "maxItems": 5, "items": {
                "type": "object",
                "properties": {
                    "id": text,
                    "title": text,
                    "severity": { "type": "string", "enum": ["informational", "low", "medium", "high", "critical"] },
                    "status": { "type": "string", "enum": ["candidate", "non_reportable", "invalid", "needs_review", "needs_reproduction"] },
                    "impact": text,
                    "evidence": texts,
                    "filePath": text,
                    "function": text,
                    "reportable": { "type": "boolean" },
                },
                "required": ["id", "title", "severity", "status", "impact", "evidence", "reportable"],
            }},
        },
        "required": ["summaryMarkdown", "coverage", "commands", "findings"],
    })
}

/// Files for a small window: what the project says is in scope, else what suits
/// the job. Lock files, tests and vendored code would waste the little room there is.
pub fn files_for_small_window(
    files: &[(String, u64)],
    scoped_paths: &[String],
    kind: &str,
    limit: usize,
) -> Vec<String> {
    let in_scope = |path: &str| {
        scoped_paths
            .iter()
            .any(|scope| path == scope || path.starts_with(&format!("{scope}/")))
    };
    let about_setup = kind == "dependency-config-review";
    let mut ranked = files
        .iter()
        .filter(|(_, size)| (1..=400_000).contains(size))
        .filter_map(|(path, size)| {
            let lower = path.to_ascii_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            let source = [
                ".sol", ".vy", ".cairo", ".move", ".huff", ".yul", ".circom", ".rs", ".go", ".py",
                ".ts", ".js",
            ]
            .iter()
            .any(|end| name.ends_with(end));
            let setup = [
                "package.json",
                "cargo.toml",
                "go.mod",
                "pyproject.toml",
                "requirements.txt",
                "foundry.toml",
                "remappings.txt",
                ".gitmodules",
                "hardhat.config.ts",
                "hardhat.config.js",
            ]
            .contains(&name)
                || lower.starts_with(".github/workflows/");
            let readme = lower == "readme.md";
            if !(source || setup || readme || in_scope(path)) || name.contains("lock") {
                return None;
            }
            let aside = [
                "test",
                "mock",
                "script",
                "example",
                "node_modules",
                "lib/",
                "vendor",
                "deploy",
                "interface",
            ]
            .iter()
            .any(|word| lower.contains(word));
            let rank = if in_scope(path) && (source || !about_setup) {
                0
            } else if about_setup == setup && (setup || source) {
                1
            } else if readme {
                2
            } else {
                3
            };
            // Real code is rarely tiny; among equals the larger file comes first.
            Some((
                rank + 4 * u8::from(aside && !in_scope(path)),
                u64::MAX - size,
                path,
            ))
        })
        .collect::<Vec<_>>();
    ranked.sort();
    ranked
        .into_iter()
        .take(limit)
        .map(|(_, _, path)| path.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_and_its_answer_always_fit_the_window() {
        for window in [2_048, 4_096, 8_192, 32_768, 131_072] {
            for thinks in [false, true] {
                let fit = JobFit::new("m", Some(window), thinks);
                let used = fit.prompt_bytes() as u32 / BYTES_PER_TOKEN as u32
                    + OVERHEAD_TOKENS
                    + fit.answer_tokens;
                assert!(used <= window, "{window}: {used}");
                assert!(!fit.ask_for_window);
            }
        }
        let unknown = JobFit::new("m", None, false);
        assert_eq!((unknown.window, unknown.ask_for_window), (4_096, true));
        assert!(unknown.compact() && !JobFit::cloud().compact());
        // The fixed texts leave most of the smallest window to the code.
        assert!((SHORT_RULES.len() + ANSWER_RULES.len()) * 3 < unknown.prompt_bytes() * 2);
    }

    #[test]
    fn slow_answers_shrink_the_next_job_down_to_a_floor() {
        let model = "slow-model-for-this-test";
        let mut windows = vec![];
        loop {
            let fit = JobFit::new(model, Some(65_536), false);
            windows.push(fit.window);
            if !fit.shrink(model) {
                break;
            }
        }
        assert_eq!(windows, [65_536, 16_384, 4_096]);
        assert_eq!(JobFit::new("another", Some(65_536), false).window, 65_536);
    }

    #[test]
    fn reads_the_window_that_lm_studio_loaded_a_model_with() {
        let newer = json!({"models": [
            {"key": "other", "loaded_instances": [{"id": "other", "config": {"context_length": 9}}]},
            {"key": "qwen", "max_context_length": 131072,
             "loaded_instances": [{"id": "qwen", "config": {"context_length": 8192}}]}]});
        assert_eq!(lmstudio_loaded_window(&newer, "qwen"), Some(8_192));
        let older = json!({"data": [{"id": "qwen", "loaded_context_length": 4096}]});
        assert_eq!(lmstudio_loaded_window(&older, "qwen"), Some(4_096));
        // Listed but not loaded: the largest possible window is not the real one.
        let idle = json!({"models": [{"key": "qwen", "max_context_length": 131072, "loaded_instances": []}]});
        assert_eq!(lmstudio_loaded_window(&idle, "qwen"), None);
    }

    #[test]
    fn cut_never_breaks_a_character_and_prefers_whole_lines() {
        assert_eq!(cut("abc", 9), "abc");
        assert_eq!(cut("line one\nline two", 12), "line one");
        assert_eq!(cut("ééé", 3), "é");
        assert_eq!(cut("é", 1), "");
    }

    #[test]
    fn a_small_window_gets_the_code_that_matters() {
        let files = [
            ("README.md", 900),
            ("package-lock.json", 300_000),
            ("package.json", 800),
            ("contracts/Vault.sol", 20_000),
            ("contracts/Tiny.sol", 200),
            ("contracts/test/Vault.t.sol", 40_000),
            ("node_modules/x/index.js", 50_000),
            ("logo.png", 9_000),
        ]
        .map(|(path, size)| (path.to_string(), size));
        let pick = |scope: &[&str], kind| {
            let scope = scope.iter().map(|s| s.to_string()).collect::<Vec<_>>();
            files_for_small_window(&files, &scope, kind, 2)
        };
        assert_eq!(
            pick(&[], "defi-exploit-class-pass"),
            ["contracts/Vault.sol", "contracts/Tiny.sol"]
        );
        assert_eq!(
            pick(&["contracts/Tiny.sol"], "scope-mapping")[0],
            "contracts/Tiny.sol"
        );
        assert_eq!(pick(&[], "dependency-config-review")[0], "package.json");
    }
}
