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

const REWRITE_SYSTEM_PROMPT: &str = "\
You are a precise writing editor. Rewrite the user's text according to the requested edit.
Return ONLY the rewritten text. Do not include any preamble, explanation, markdown code fences, or surrounding quotation marks. Preserve the original meaning and facts.";

const CRITIQUE_SYSTEM_PROMPT: &str = "\
You are a crisp writing editor reviewing a draft. Return structured JSON with:
- readability: short label such as \"Easy\", \"Moderate\", or \"Dense\".
- tone: short 1-3 word description of the current tone (e.g. \"Casual\", \"Polite\", \"Overly formal\").
- suggestions: 2 to 5 concrete, high-impact edits. Each suggestion has:
  - category: one of clarity, tone, conciseness, grammar
  - issue: brief explanation of what to improve (under 18 words)
  - original: an exact short phrase copied verbatim from the draft
  - suggested: the improved replacement phrase
Only suggest edits grounded in the actual draft text.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum TransformMode {
    Tighten,
    Clearer,
    Friendlier,
    Direct,
    Bulletize,
    FixGrammar,
    Tldr,
    Custom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum CritiqueCategory {
    Clarity,
    Tone,
    Conciseness,
    Grammar,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CritiqueSuggestion {
    pub category: CritiqueCategory,
    pub issue: String,
    pub original: String,
    pub suggested: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CritiqueResult {
    pub readability: String,
    pub tone: String,
    pub suggestions: Vec<CritiqueSuggestion>,
}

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

pub async fn rewrite(
    config: &Ollama,
    text: &str,
    mode: TransformMode,
    instruction: Option<&str>,
) -> Result<String, OllamaError> {
    let directive = rewrite_directive(mode, instruction);
    let user_prompt = format!("Edit request: {directive}\n\nText:\n{text}");

    let payload = json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": REWRITE_SYSTEM_PROMPT },
            { "role": "user", "content": user_prompt },
        ],
        "options": { "temperature": 0.3 },
        "stream": false,
    });

    let raw = send_chat(config, payload).await?;

    Ok(clean_rewritten_output(&raw))
}

pub async fn critique(config: &Ollama, text: &str) -> Result<CritiqueResult, OllamaError> {
    let payload = json!({
        "model": config.model,
        "messages": [
            { "role": "system", "content": CRITIQUE_SYSTEM_PROMPT },
            { "role": "user", "content": text },
        ],
        "format": critique_schema(),
        "options": { "temperature": 0.2 },
        "stream": false,
    });

    let content = send_chat(config, payload).await?;
    let parsed: CritiqueResult =
        serde_json::from_str(&content).map_err(|_| OllamaError::InvalidResponse)?;

    Ok(normalize_critique(parsed))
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

fn rewrite_directive(mode: TransformMode, custom: Option<&str>) -> String {
    match mode {
        TransformMode::Tighten => {
            "Make this significantly tighter and more concise while preserving every key fact."
                .to_string()
        }
        TransformMode::Clearer => {
            "Improve clarity and flow using plain, natural language.".to_string()
        }
        TransformMode::Friendlier => {
            "Warm up the tone so it sounds friendly and approachable without being cheesy."
                .to_string()
        }
        TransformMode::Direct => {
            "Make this direct, confident, and action-oriented. Cut hedging and filler.".to_string()
        }
        TransformMode::Bulletize => {
            "Rewrite this as crisp, scannable bullet points starting with '- '.".to_string()
        }
        TransformMode::FixGrammar => {
            "Fix spelling, grammar, and punctuation only. Keep wording and tone as close to the original as possible."
                .to_string()
        }
        TransformMode::Tldr => {
            "Distill this into a crisp 1-2 sentence TL;DR.".to_string()
        }
        TransformMode::Custom => custom.unwrap_or("Improve clarity and flow.").trim().to_string(),
    }
}

fn clean_rewritten_output(raw: &str) -> String {
    let trimmed = raw.trim();

    if let Some(inner) = trimmed.strip_prefix("```").and_then(|rest| rest.strip_suffix("```")) {
        let without_lang = inner
            .find('\n')
            .filter(|&index| !inner[..index].contains(' '))
            .map_or(inner, |index| &inner[index + 1..]);

        return without_lang.trim().to_string();
    }

    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        return trimmed[1..trimmed.len() - 1].trim().to_string();
    }

    trimmed.to_string()
}

fn critique_schema() -> serde_json::Value {
    json!({
        "type": "object",
        "properties": {
            "readability": { "type": "string" },
            "tone": { "type": "string" },
            "suggestions": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "category": {
                            "type": "string",
                            "enum": ["clarity", "tone", "conciseness", "grammar"]
                        },
                        "issue": { "type": "string" },
                        "original": { "type": "string" },
                        "suggested": { "type": "string" }
                    },
                    "required": ["category", "issue", "original", "suggested"]
                }
            }
        },
        "required": ["readability", "tone", "suggestions"]
    })
}

fn normalize_critique(raw: CritiqueResult) -> CritiqueResult {
    let readability = {
        let cleaned = raw.readability.trim();
        if cleaned.is_empty() {
            "Moderate".to_string()
        } else {
            cleaned.chars().take(40).collect()
        }
    };

    let tone = {
        let cleaned = raw.tone.trim();
        if cleaned.is_empty() {
            "Neutral".to_string()
        } else {
            cleaned.chars().take(50).collect()
        }
    };

    let suggestions = raw
        .suggestions
        .into_iter()
        .filter_map(|item| {
            let issue: String = item.issue.trim().chars().take(240).collect();
            let original = item.original.trim().to_string();
            let suggested = item.suggested.trim().to_string();

            if issue.is_empty() || original.is_empty() || suggested.is_empty() || original == suggested {
                return None;
            }

            Some(CritiqueSuggestion {
                category: item.category,
                issue,
                original,
                suggested,
            })
        })
        .take(5)
        .collect();

    CritiqueResult {
        readability,
        tone,
        suggestions,
    }
}
