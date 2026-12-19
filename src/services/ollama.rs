use laravel::errors::Status;
use laravel::http::client::{self, Error as ClientError};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::config::services::Ollama;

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
    message: ChatMessage,
}

pub async fn chat(config: &Ollama, messages: &[ChatMessage]) -> Result<String, OllamaError> {
    let base_url = config.url.trim_end_matches('/');

    let response = client::post(format!("{base_url}/api/chat"))
        .json(json!({
            "model": config.model,
            "messages": messages,
            "stream": false,
        }))
        .timeout(config.timeout)
        .ensure_successful()
        .await
        .map_err(|error| map_client_error(error, base_url))?;

    let result: OllamaChatResponse = response
        .json()
        .map_err(|_| OllamaError::InvalidResponse)?;

    Ok(result.message.content)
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
