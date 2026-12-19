//! Logs users in and out.

use std::net::IpAddr;

use laravel::auth::Auth;
use laravel::hash::Password;
use laravel::inertia::{self, Inertia, Page, props};
use laravel::prelude::*;
use laravel::rate_limit::{self, Limit};
use laravel::validation::{ValidRequest, invalid};

use crate::http::handlers::dashboard;
use crate::models::User;

/// The login form.
#[laravel::input]
#[validate(anyone)]
pub struct Login {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required)]
    password: Password,
    #[serde(default)]
    remember: bool,
}

/// Displays the login page.
#[laravel::auth::page(login)]
pub async fn create() -> Page {
    inertia::render("auth/Login", props! { canResetPassword => true })
}

/// Handles an incoming authentication request.
pub async fn store(auth: Auth<User>, login: ValidRequest<Login>) -> laravel::Result<Redirect> {
    let limit = Limit::per_minute(5);
    let key = throttle_key(&login.email, login.request().ip()).await?;

    if let Err(too_many) = rate_limit::check(&key, limit).await? {
        let seconds = too_many.retry_after().as_secs().max(1);
        invalid!(email => format!("Too many login attempts. Please try again in {seconds} seconds."));
    }

    let Some(user) = auth.validate(&login.email, &login.password).await? else {
        rate_limit::hit(&key, limit).await?;
        invalid!(email => "These credentials do not match our records.");
    };

    rate_limit::clear(&key).await?;

    auth.login(&user).remember(login.remember).await?;

    Ok(Redirect::intended(dashboard::show, ()))
}

/// The key that counts failed login attempts from `ip`: the user's ID when the email address
/// belongs to an account, so attempts against one account share a limit however its address is
/// spelled, or else the address itself.
async fn throttle_key(email: &str, ip: IpAddr) -> laravel::Result<String> {
    Ok(match User::first_where(User::email.eq(email)).await? {
        Some(user) => format!("login:user:{}|{ip}", user.id),
        None => format!("login:{email}|{ip}"),
    })
}

/// Logs the user out.
pub async fn destroy(auth: Auth<User>, inertia: Inertia) -> laravel::Result<Redirect> {
    auth.logout().await?;

    inertia.clear_history();

    Ok(Redirect::to("/"))
}
