use laravel::http::UploadedFile;
use laravel::model::create;
use laravel::prelude::*;
use laravel::storage;

use crate::http::handlers::logmind;
use crate::jobs::IngestLogFile;
use crate::models::{LogSource, LogSourcePolicy, LogSourceStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreLogSource {
    #[validate(
        required,
        extensions("log", "txt", "json", "jsonl", "ndjson", "csv"),
        max_kilobytes(102400)
    )]
    pub file: UploadedFile,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreLogSource>,
) -> laravel::Result<Redirect> {
    let display_name = sanitize_display_name(input.file.client_name());
    let byte_size = input.file.size() as i64;
    let stored_path = input.file.store("logmind").await?;

    let source = create!(LogSource {
        user_id: user.id,
        display_name,
        stored_path,
        byte_size,
        status: LogSourceStatus::Queued,
    })
    .await?;

    IngestLogFile {
        log_source_id: source.id,
    }
    .dispatch()
    .await?;

    Ok(redirect!(logmind::show))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    source: LogSource,
) -> laravel::Result<Redirect> {
    user.authorize(LogSourcePolicy::delete, &source).await?;

    let stored_path = source.stored_path.clone();
    source.delete().await?;

    let _ = storage::delete(&stored_path).await;

    Ok(redirect!(logmind::show))
}

fn sanitize_display_name(name: &str) -> String {
    let basename = name.rsplit(['/', '\\']).next().unwrap_or("uploaded.log");
    let cleaned: String = basename
        .chars()
        .filter(|ch| !ch.is_control())
        .take(180)
        .collect();

    if cleaned.trim().is_empty() {
        "uploaded.log".to_string()
    } else {
        cleaned.trim().to_string()
    }
}
