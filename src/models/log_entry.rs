use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::{ErrorGroup, LogSeverity, LogSource, User};

#[model]
pub struct LogEntry {
    pub id: u64,
    pub user_id: u64,
    pub log_source_id: u64,
    pub error_group_id: Option<u64>,
    pub line_number: i64,
    pub severity: LogSeverity,
    pub service: Option<String>,
    pub timestamp: Option<Timestamp>,
    pub message: String,
    pub raw_line: String,
    pub trace_id: Option<String>,
    pub request_id: Option<String>,
    #[default]
    pub is_malformed: bool,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub log_source: BelongsTo<LogSource>,
    #[belongs_to]
    pub error_group: BelongsTo<Option<ErrorGroup>>,
}
