//! What a local model server says its models are for.
//!
//! Servers list every model they hold, including ones that only embed, rank, decide or speak.
//! Those cannot write a review. Newer servers say which is which; for older ones the map stays
//! empty and the window falls back to judging by name.

use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

/// Model name to whether it can hold a chat. Models the server says nothing about are left out.
pub type CanChat = BTreeMap<String, bool>;

const TIMEOUT: Duration = Duration::from_secs(5);

/// Ollama answers one model at a time. A model's digest changes when the model does, so an
/// answer stays valid for as long as the digest is the same.
static OLLAMA_ANSWERS: LazyLock<Mutex<HashMap<(String, String), bool>>> =
    LazyLock::new(Default::default);

#[derive(Debug, Default, Deserialize)]
struct LmStudioModels {
    /// `/api/v1/models`
    #[serde(default)]
    models: Vec<LmStudioModel>,
    /// `/api/v0/models`
    #[serde(default)]
    data: Vec<LmStudioModel>,
}

#[derive(Debug, Deserialize)]
struct LmStudioModel {
    #[serde(alias = "key")]
    id: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Debug, Deserialize)]
struct OllamaShow {
    capabilities: Option<Vec<String>>,
}

fn lmstudio_can_chat(list: LmStudioModels) -> CanChat {
    list.models
        .into_iter()
        .chain(list.data)
        .map(|model| (model.id, matches!(model.kind.as_str(), "llm" | "vlm")))
        .collect()
}

/// `endpoint` is the OpenAI-compatible address, for example `http://localhost:1234/v1`.
pub async fn lmstudio(client: &reqwest::Client, endpoint: &str) -> CanChat {
    let base = endpoint.trim_end_matches('/').trim_end_matches("/v1");
    let mut answer = CanChat::new();
    // The newer list knows more kinds, so it is read last and wins.
    for path in ["/api/v0/models", "/api/v1/models"] {
        let Ok(response) = client
            .get(format!("{base}{path}"))
            .timeout(TIMEOUT)
            .send()
            .await
        else {
            break;
        };
        if let Ok(list) = response.json::<LmStudioModels>().await {
            answer.extend(lmstudio_can_chat(list));
        }
    }
    answer
}

/// `models` holds each model's name and digest.
pub async fn ollama(
    client: &reqwest::Client,
    endpoint: &str,
    models: &[(String, String)],
) -> CanChat {
    let mut answer = CanChat::new();
    for model in models {
        let known = OLLAMA_ANSWERS
            .lock()
            .ok()
            .and_then(|answers| answers.get(model).copied());
        if let Some(can_chat) = known {
            answer.insert(model.0.clone(), can_chat);
            continue;
        }
        let Ok(response) = client
            .post(format!("{endpoint}/api/show"))
            .json(&serde_json::json!({ "model": model.0 }))
            .timeout(TIMEOUT)
            .send()
            .await
        else {
            // The server stopped answering. The next check asks again.
            break;
        };
        let Ok(OllamaShow {
            capabilities: Some(capabilities),
        }) = response.json::<OllamaShow>().await
        else {
            continue;
        };
        let can_chat = capabilities.iter().any(|name| name == "completion");
        answer.insert(model.0.clone(), can_chat);
        if let Ok(mut answers) = OLLAMA_ANSWERS.lock() {
            answers.insert(model.clone(), can_chat);
        }
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(json: &str) -> CanChat {
        lmstudio_can_chat(serde_json::from_str(json).unwrap())
    }

    #[test]
    fn reads_both_lm_studio_lists() {
        let older = parse(
            r#"{"object":"list","data":[
                {"id":"text-embedding-nomic-embed-text-v1.5","object":"model","type":"embeddings"},
                {"id":"qwen2-vl-7b-instruct","type":"vlm"},{"id":"gemma-3-12b","type":"llm"}]}"#,
        );
        assert_eq!(older["text-embedding-nomic-embed-text-v1.5"], false);
        assert_eq!(older["qwen2-vl-7b-instruct"], true);
        assert_eq!(older["gemma-3-12b"], true);
        let newer = parse(
            r#"{"models":[{"type":"embedding","key":"e"},{"type":"decision","key":"d"},
                {"type":"llm","key":"l","loaded_instances":[]}]}"#,
        );
        assert_eq!(
            newer.into_iter().collect::<Vec<_>>(),
            [("d".into(), false), ("e".into(), false), ("l".into(), true)]
        );
    }

    #[test]
    fn says_nothing_about_answers_it_does_not_know() {
        assert!(parse(r#"{"error":"Unexpected endpoint"}"#).is_empty());
        let show: OllamaShow = serde_json::from_str(r#"{"template":"x"}"#).unwrap();
        assert!(show.capabilities.is_none());
    }
}
