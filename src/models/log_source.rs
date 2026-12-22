use laravel::auth::policy;
use laravel::db::{self, Json};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ErrorGroup, LogEntry, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LogSourceStatus {
    Queued,
    Ingesting,
    Ready,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct TimelineBucket {
    pub bucket: String,
    pub errors: i64,
    pub warnings: i64,
    pub info: i64,
}

#[model]
pub struct LogSource {
    pub id: u64,
    pub user_id: u64,
    pub display_name: String,
    #[serde(skip)]
    pub stored_path: String,
    #[default]
    pub byte_size: i64,
    #[default]
    pub bytes_processed: i64,
    #[default]
    pub status: LogSourceStatus,
    #[default]
    pub total_lines: i64,
    #[default]
    pub error_count: i64,
    #[default]
    pub warning_count: i64,
    #[default]
    pub info_count: i64,
    #[default]
    pub malformed_count: i64,
    #[default]
    pub services: Json<Vec<String>>,
    #[default]
    pub timeline: Json<Vec<TimelineBucket>>,
    pub error_message: Option<String>,
    pub ingested_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub error_groups: HasMany<ErrorGroup>,
    #[has_many]
    pub log_entries: HasMany<LogEntry>,
}

pub struct LogSourcePolicy;

#[policy]
impl LogSourcePolicy {
    pub fn view(user: &User, source: &LogSource) -> bool {
        user.id == source.user_id
    }

    pub fn delete(user: &User, source: &LogSource) -> bool {
        user.id == source.user_id
    }
}
