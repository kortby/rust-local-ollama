use laravel::config::Section;
use laravel::model::{create, update};
use laravel::prelude::*;

use crate::config::services::Ollama;
use crate::jobs::resolve_ollama_config;
use crate::models::{LogMindSetting, User};
use crate::services::ollama::{self, OllamaStatus};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateLogMindSettings {
    #[validate(required, url, max_length(255))]
    pub ollama_url: String,
    #[validate(required, max_length(120))]
    pub ollama_model: String,
}

pub async fn status(
    Authenticated(user): Authenticated<User>,
    default_ollama: Section<Ollama>,
) -> laravel::Result<Json<OllamaStatus>> {
    let config = resolve_ollama_config(user.id, &default_ollama).await?;
    let status = ollama::check_connection(&config.url, 5.seconds().into()).await;

    Ok(Json(status))
}

pub async fn update(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<UpdateLogMindSettings>,
) -> laravel::Result<Redirect> {
    let url = input.ollama_url.trim().trim_end_matches('/').to_string();
    if !is_allowed_local_url(&url) {
        laravel::validation::invalid! {
            ollama_url => "LogMind only allows local Ollama URLs (http://127.0.0.1, localhost, or [::1]).",
        };
    }

    let existing = LogMindSetting::query()
        .filter(LogMindSetting::user_id.eq(user.id))
        .first()
        .await?;

    if let Some(mut setting) = existing {
        update!(setting {
            ollama_url: url,
            ollama_model: input.ollama_model.trim().to_string(),
        })
        .await?;
    } else {
        create!(LogMindSetting {
            user_id: user.id,
            ollama_url: url,
            ollama_model: input.ollama_model.trim().to_string(),
        })
        .await?;
    }

    Ok(Redirect::to("/logmind?tab=settings"))
}

fn is_allowed_local_url(raw: &str) -> bool {
    let Ok(parsed) = laravel::http::client::reqwest::Url::parse(raw) else {
        return false;
    };
    if !matches!(parsed.scheme(), "http" | "https") {
        return false;
    }
    matches!(
        parsed.host_str(),
        Some("127.0.0.1" | "localhost" | "[::1]" | "::1" | "host.docker.internal")
    )
}
