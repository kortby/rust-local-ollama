use laravel::config::Section;
use laravel::prelude::*;
use serde::Serialize;

use crate::config::services::Ollama;
use crate::services::ollama::{self, TransformMode};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreRewrite {
    #[validate(required, max_length(16000))]
    pub text: String,
    pub mode: TransformMode,
    #[validate(max_length(500))]
    pub instruction: Option<String>,
}

#[derive(Serialize)]
pub struct RewriteResponse {
    pub rewritten: String,
    pub mode: TransformMode,
    pub model: String,
}

pub async fn store(
    ollama_config: Section<Ollama>,
    Valid(input): Valid<StoreRewrite>,
) -> laravel::Result<Json<RewriteResponse>> {
    if input.mode == TransformMode::Custom
        && input
            .instruction
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
    {
        laravel::validation::invalid! {
            instruction => "Please enter a custom edit instruction.",
        };
    }

    let rewritten = ollama::rewrite(
        &ollama_config,
        &input.text,
        input.mode,
        input.instruction.as_deref(),
    )
    .await?;

    Ok(Json(RewriteResponse {
        rewritten,
        mode: input.mode,
        model: ollama_config.model.clone(),
    }))
}
