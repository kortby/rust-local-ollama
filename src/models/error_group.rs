use laravel::auth::policy;
use laravel::db::{self, Json};
use laravel::model::{BelongsTo, HasMany, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{LogEntry, LogInvestigation, LogSource, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum LogSeverity {
    Error,
    Warning,
    Info,
    Debug,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, db::Json)]
pub struct GroupCorrelation {
    pub group_id: u64,
    pub basis: String,
    pub detail: String,
}

#[model]
pub struct ErrorGroup {
    pub id: u64,
    pub user_id: u64,
    pub log_source_id: u64,
    pub fingerprint: String,
    pub signature: String,
    pub sample_message: String,
    pub severity: LogSeverity,
    pub service: Option<String>,
    #[default]
    pub occurrence_count: i64,
    pub first_seen_at: Option<Timestamp>,
    pub last_seen_at: Option<Timestamp>,
    #[default]
    pub is_spike: bool,
    pub spike_note: Option<String>,
    #[default]
    pub correlations: Json<Vec<GroupCorrelation>>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub log_source: BelongsTo<LogSource>,
    #[has_many]
    pub entries: HasMany<LogEntry>,
    #[has_many]
    pub investigations: HasMany<LogInvestigation>,
}

pub struct ErrorGroupPolicy;

#[policy]
impl ErrorGroupPolicy {
    pub fn view(user: &User, group: &ErrorGroup) -> bool {
        user.id == group.user_id
    }

    pub fn investigate(user: &User, group: &ErrorGroup) -> bool {
        user.id == group.user_id
    }
}
