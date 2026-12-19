use laravel::model::update;
use laravel::prelude::*;

use crate::models::{ActionItem, ActionItemPolicy, User};

#[laravel::input]
#[validate(authorize(ActionItemPolicy::update, route))]
pub struct UpdateActionItem {
    pub completed: bool,
}

pub async fn update(
    mut action_item: ActionItem,
    Valid(input): Valid<UpdateActionItem>,
) -> laravel::Result<Redirect> {
    let completed_at = input.completed.then(|| laravel::now().timestamp());

    update!(action_item {
        completed: input.completed,
        completed_at: completed_at,
    })
    .await?;

    Ok(Redirect::back())
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    action_item: ActionItem,
) -> laravel::Result<Redirect> {
    user.authorize(ActionItemPolicy::delete, &action_item)
        .await?;

    action_item.delete().await?;

    Ok(Redirect::back())
}
