use laravel::auth::policy;
use laravel::db::Json;
use laravel::model::{BelongsTo, Faker, HasMany, IntoCreate, create, factory, model};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::models::{ActionItem, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InklingStatus {
    Pending,
    Processing,
    Ready,
    Failed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
pub enum InklingKind {
    Idea,
    Task,
    Meeting,
    Reference,
    Decision,
    Journal,
}

#[model]
pub struct Inkling {
    pub id: u64,
    pub user_id: u64,
    pub raw_content: String,
    #[default]
    pub status: InklingStatus,
    pub title: Option<String>,
    pub summary: Option<String>,
    pub kind: Option<InklingKind>,
    #[default]
    pub tags: Json<Vec<String>>,
    #[default]
    pub entities: Json<Vec<String>>,
    pub error_message: Option<String>,
    pub organized_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[has_many]
    pub action_items: HasMany<ActionItem>,
}

pub struct InklingPolicy;

#[policy]
impl InklingPolicy {
    pub fn view(user: &User, inkling: &Inkling) -> bool {
        user.id == inkling.user_id
    }

    pub fn update(user: &User, inkling: &Inkling) -> bool {
        user.id == inkling.user_id
    }

    pub fn delete(user: &User, inkling: &Inkling) -> bool {
        user.id == inkling.user_id
    }
}

#[factory(Inkling)]
pub struct InklingFactory;

impl InklingFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Inkling> {
        create!(Inkling {
            user: User::factory(),
            raw_content: fake.paragraph(),
        })
    }

    pub fn ready(self) -> Self {
        self.state(|inkling, _| {
            inkling
                .status(InklingStatus::Ready)
                .title(Some("Sample inkling".to_string()))
                .summary(Some("A concise summary.".to_string()))
                .kind(Some(InklingKind::Idea))
                .organized_at(Some(laravel::now().timestamp()))
        })
    }
}
