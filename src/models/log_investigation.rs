use laravel::auth::policy;
use laravel::db::Json;
use laravel::model::{BelongsTo, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ErrorGroup, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InvestigationStatus {
    Pending,
    Running,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum ConfidenceLevel {
    Low,
    Medium,
    High,
}

#[model]
pub struct LogInvestigation {
    pub id: u64,
    pub user_id: u64,
    pub error_group_id: u64,
    pub fingerprint: String,
    pub model: String,
    #[default]
    pub status: InvestigationStatus,
    pub summary: Option<String>,
    #[default]
    pub symptoms: Json<Vec<String>>,
    #[default]
    pub root_causes: Json<Vec<String>>,
    pub confidence: Option<ConfidenceLevel>,
    pub confidence_reason: Option<String>,
    #[default]
    pub supporting_entry_ids: Json<Vec<u64>>,
    #[default]
    pub next_steps: Json<Vec<String>>,
    #[default]
    pub possible_solutions: Json<Vec<String>>,
    #[default]
    pub occurrence_count_at_run: i64,
    pub error_message: Option<String>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub error_group: BelongsTo<ErrorGroup>,
}

pub struct LogInvestigationPolicy;

#[policy]
impl LogInvestigationPolicy {
    pub fn view(user: &User, investigation: &LogInvestigation) -> bool {
        user.id == investigation.user_id
    }

    pub fn delete(user: &User, investigation: &LogInvestigation) -> bool {
        user.id == investigation.user_id
    }
}
