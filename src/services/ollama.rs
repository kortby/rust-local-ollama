use laravel::errors::Status;
use laravel::http::client::{self, Error as ClientError};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::services::Ollama;
use crate::models::InklingKind;

const ORGANIZE_SYSTEM_PROMPT: &str = "\
You organize raw personal notes (inklings) into clean structured JSON.
Rules:
- title: concise 3-8 word title capturing the core point.
- summary: one clear sentence summarizing the note.
- kind: choose the single best fit from idea, task, meeting, reference, decision, journal.
- tags: 1-5 short lowercase topic tags (single words or short kebab-case phrases).
- entities: notable people, projects, companies, or tools explicitly mentioned (empty if none).
- action_items: concrete follow-up tasks explicitly implied by the note, each with title and optional due_hint (null if no timeframe mentioned). Leave empty if there are no real tasks.
Do not invent facts not grounded in the note.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "lowercase")]
pub enum ChatRole {
    User,
    Assistant,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatMessage {
    pub role: ChatRole,
    pub content: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrganizedActionItem {
    pub title: String,
    pub due_hint: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct OrganizedInkling {
    pub title: String,
    pub summary: String,
    pub kind: InklingKind,
    pub tags: Vec<String>,
    pub entities: Vec<String>,
    pub action_items: Vec<OrganizedActionItem>,
}

#[derive(Debug, thiserror::Error, Status)]
pub enum OllamaError {
    #[error("Could not reach Ollama at {url}. Make sure Ollama is running locally.")]
    #[status(502)]
    Unreachable { url: String },

    #[error("Ollama request timed out.")]
    #[status(504)]
    Timeout,

    #[error("Ollama returned an error ({status}). {detail}")]
    #[status(502)]
    RequestFailed { status: u16, detail: String },

    #[error("Ollama returned an unexpected response format.")]
    #[status(502)]
    InvalidResponse,
}

#[derive(Deserialize)]
struct OllamaChatResponse {
    message: OllamaMessage,
}

#[derive(Deserialize)]
struct OllamaMessage {
    content: String,
}

pub async fn chat(config: &Ollama, messages: &[ChatMessage]) -> Result<String, OllamaError> {
    let payload = json!({
        "model": config.model,
        "messages": messages,
        "stream": false,
    });

    send_chat(config, payload).await
}

pub async fn organize(
    config: &Ollama,
    raw_content: &str,
) -> Result<OrganizedInkling, OllamaError> {
    let payload = json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": ORGANIZE_SYSTEM_PROMPT },
            { "role": "user", "content": raw_content },
        ],
        "format": organize_schema(),
        "options": { "temperature": 0.2 },
        "stream": false,
    });

    let content = send_chat(config, payload).await?;
    let parsed: OrganizedInkling =
        serde_json::from_str(&content).map_err(|_| OllamaError::InvalidResponse)?;

    Ok(normalize_organized(parsed, raw_content))
}

async fn send_chat(config: &Ollama, payload: serde_json::Value) -> Result<String, OllamaError> {
    let base_url = config.url.trim_end_matches('/');

    let response = client::post(format!("{base_url}/api/chat"))
        .json(payload)
        .timeout(config.timeout)
        .ensure_successful()
        .await
        .map_err(|error| map_client_error(error, base_url))?;

    let result: OllamaChatResponse = response
        .json()
        .map_err(|_| OllamaError::InvalidResponse)?;

    Ok(result.message.content)
}

fn organize_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "title": { "type": "string" },
            "summary": { "type": "string" },
            "kind": {
                "type": "string",
                "enum": ["idea", "task", "meeting", "reference", "decision", "journal"]
            },
            "tags": {
                "type": "array",
                "items": { "type": "string" }
            },
            "entities": {
                "type": "array",
                "items": { "type": "string" }
            },
            "action_items": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "title": { "type": "string" },
                        "due_hint": { "type": ["string", "null"] }
                    },
                    "required": ["title", "due_hint"]
                }
            }
        },
        "required": ["title", "summary", "kind", "tags", "entities", "action_items"]
    })
}

fn normalize_organized(raw: OrganizedInkling, fallback_content: &str) -> OrganizedInkling {
    let trimmed_title = raw.title.trim();
    let title = if trimmed_title.is_empty() {
        fallback_content
            .lines()
            .next()
            .unwrap_or("Untitled inkling")
            .trim()
            .chars()
            .take(80)
            .collect()
    } else {
        trimmed_title.chars().take(120).collect()
    };

    let summary = raw.summary.trim().chars().take(500).collect();
    let tags = dedupe_labels(raw.tags, true, 6);
    let entities = dedupe_labels(raw.entities, false, 8);
    let action_items = raw
        .action_items
        .into_iter()
        .filter_map(|item| {
            let title: String = item.title.trim().chars().take(240).collect();
            if title.is_empty() {
                return None;
            }
            let due_hint = item
                .due_hint
                .map(|hint| hint.trim().chars().take(80).collect::<String>())
                .filter(|hint| !hint.is_empty());

            Some(OrganizedActionItem { title, due_hint })
        })
        .take(10)
        .collect();

    OrganizedInkling {
        title,
        summary,
        kind: raw.kind,
        tags,
        entities,
        action_items,
    }
}

fn dedupe_labels(values: Vec<String>, lowercase: bool, limit: usize) -> Vec<String> {
    let mut seen = Vec::new();
    let mut result = Vec::new();

    for value in values {
        let cleaned = value.trim();
        if cleaned.is_empty() {
            continue;
        }
        let normalized = if lowercase {
            cleaned.to_lowercase()
        } else {
            cleaned.to_string()
        };
        let key = normalized.to_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.push(key);
        result.push(normalized);
        if result.len() >= limit {
            break;
        }
    }

    result
}

fn map_client_error(error: ClientError, url: &str) -> OllamaError {
    match error {
        ClientError::Connection(inner) if inner.is_timeout() => OllamaError::Timeout,
        ClientError::Connection(_) => OllamaError::Unreachable {
            url: url.to_string(),
        },
        ClientError::Status(response) => OllamaError::RequestFailed {
            status: response.status().as_u16(),
            detail: extract_error_detail(&response.text()),
        },
        ClientError::Decode(_) | ClientError::Invalid(_) => OllamaError::InvalidResponse,
        _ => OllamaError::InvalidResponse,
    }
}

fn extract_error_detail(body: &str) -> String {
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|json| json["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| body.chars().take(200).collect())
}
