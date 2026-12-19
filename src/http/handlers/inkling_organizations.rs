use laravel::model::update;
use laravel::prelude::*;

use crate::http::handlers::inklings;
use crate::jobs::OrganizeInkling;
use crate::models::{Inkling, InklingPolicy, InklingStatus, User};

pub async fn store(
    Authenticated(user): Authenticated<User>,
    mut inkling: Inkling,
) -> laravel::Result<Redirect> {
    user.authorize(InklingPolicy::update, &inkling).await?;

    update!(inkling {
        status: InklingStatus::Pending,
        error_message: None::<String>,
    })
    .await?;

    OrganizeInkling {
        inkling_id: inkling.id,
    }
    .dispatch()
    .await?;

    Ok(redirect!(inklings::index))
}
