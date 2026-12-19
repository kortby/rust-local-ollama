use laravel::auth::policy;
use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

use crate::models::{Inkling, User};

#[model]
pub struct ActionItem {
    pub id: u64,
    pub user_id: u64,
    pub inkling_id: u64,
    pub title: String,
    pub due_hint: Option<String>,
    #[default]
    pub completed: bool,
    pub completed_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to]
    pub user: BelongsTo<User>,
    #[belongs_to]
    pub inkling: BelongsTo<Inkling>,
}

pub struct ActionItemPolicy;

#[policy]
impl ActionItemPolicy {
    pub fn update(user: &User, item: &ActionItem) -> bool {
        user.id == item.user_id
    }

    pub fn delete(user: &User, item: &ActionItem) -> bool {
        user.id == item.user_id
    }
}

#[factory(ActionItem)]
pub struct ActionItemFactory;

impl ActionItemFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<ActionItem> {
        create!(ActionItem {
            user: User::factory(),
            inkling: Inkling::factory(),
            title: fake.sentence(),
        })
    }
}
