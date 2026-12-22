use laravel::config::Section;
use laravel::model::create;
use laravel::prelude::*;

use crate::config::services::Ollama;
use crate::jobs::{RunLogInvestigation, resolve_ollama_config};
use crate::models::{
    ErrorGroup, ErrorGroupPolicy, InvestigationStatus, LogInvestigation, LogInvestigationPolicy,
    User,
};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    default_ollama: Section<Ollama>,
    error_group: ErrorGroup,
) -> laravel::Result<Redirect> {
    user.authorize(ErrorGroupPolicy::investigate, &error_group)
        .await?;

    let ollama_config = resolve_ollama_config(user.id, &default_ollama).await?;

    let investigation = create!(LogInvestigation {
        user_id: user.id,
        error_group_id: error_group.id,
        fingerprint: error_group.fingerprint.clone(),
        model: ollama_config.model,
        status: InvestigationStatus::Pending,
        occurrence_count_at_run: error_group.occurrence_count,
    })
    .await?;

    RunLogInvestigation {
        investigation_id: investigation.id,
    }
    .dispatch()
    .await?;

    Ok(Redirect::to("/logmind?tab=investigations"))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    log_investigation: LogInvestigation,
) -> laravel::Result<Redirect> {
    user.authorize(LogInvestigationPolicy::delete, &log_investigation)
        .await?;

    log_investigation.delete().await?;

    Ok(Redirect::to("/logmind?tab=investigations"))
}
