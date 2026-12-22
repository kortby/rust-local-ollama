use laravel::model::{BelongsTo, model};
use laravel::time::Timestamp;

use crate::models::User;

#[model(table = "logmind_settings")]
pub struct LogMindSetting {
    pub id: u64,
    pub user_id: u64,
    pub ollama_url: String,
    pub ollama_model: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
}
