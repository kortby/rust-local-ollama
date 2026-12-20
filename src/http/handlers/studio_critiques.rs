use laravel::config::Section;
use laravel::prelude::*;
use serde::Serialize;

use crate::config::services::Ollama;
use crate::services::ollama::{self, CritiqueResult};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreCritique {
    #[validate(required, max_length(16000))]
    pub text: String,
}

#[derive(Serialize)]
pub struct CritiqueResponse {
    pub critique: CritiqueResult,
    pub model: String,
}

pub async fn store(
    ollama_config: Section<Ollama>,
    Valid(input): Valid<StoreCritique>,
) -> laravel::Result<Json<CritiqueResponse>> {
    let critique = ollama::critique(&ollama_config, &input.text).await?;

    Ok(Json(CritiqueResponse {
        critique,
        model: ollama_config.model.clone(),
    }))
}
