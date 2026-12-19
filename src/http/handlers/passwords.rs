//! Resets, updates, and confirms passwords.

use laravel::auth::{Auth, Passwords};
use laravel::hash::Password;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::validation::invalid;

use crate::http::handlers::{dashboard, sessions};
use crate::models::User;

/// The form that requests a password reset link.
#[laravel::input]
#[validate(anyone)]
pub struct ForgotPassword {
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
}

/// The email address in a password reset link.
#[laravel::query]
pub struct ResetLink {
    #[default]
    email: String,
}

/// The form that sets a new password from a reset link.
#[laravel::input]
#[validate(anyone)]
pub struct NewPassword {
    #[validate(required)]
    token: String,
    #[transform(lowercase)]
    #[validate(required, email)]
    email: String,
    #[validate(required, password, confirmed)]
    password: Password,
}

/// The profile form that changes the user's password.
#[laravel::input]
#[validate(authenticated)]
pub struct UpdatePassword {
    #[validate(required, current_password)]
    current_password: Password,
    #[validate(required, password, confirmed)]
    password: Password,
}

/// The form that confirms the user's password.
#[laravel::input]
#[validate(authenticated)]
pub struct ConfirmPassword {
    #[validate(required)]
    password: Password,
}

/// Displays the password reset link request page.
pub async fn show_forgot_password() -> Page {
    inertia::render("auth/ForgotPassword", ())
}

/// Handles an incoming password reset link request.
pub async fn send_reset_link(
    passwords: Passwords<User>,
    Valid(form): Valid<ForgotPassword>,
) -> laravel::Result<Redirect> {
    passwords.send_reset_link(&form.email).await?;

    Ok(Redirect::back().with(
        "status",
        "If that email has an account, we've sent it a password reset link.",
    ))
}

/// Displays the password reset page.
#[laravel::auth::page(reset_password)]
pub async fn show_reset_password(Params(token): Params<String>, Query(ResetLink { email }): Query<ResetLink>) -> Page {
    inertia::render("auth/ResetPassword", props! { token, email })
}

/// Handles an incoming new password request.
pub async fn reset_password(passwords: Passwords<User>, Valid(form): Valid<NewPassword>) -> laravel::Result<Redirect> {
    passwords.reset(&form.email, &form.token, &form.password).await?;

    Ok(redirect!(sessions::create).with("status", "Your password has been reset."))
}

/// Changes the logged-in user's password.
pub async fn update(auth: Auth<User>, Valid(form): Valid<UpdatePassword>) -> laravel::Result<Redirect> {
    auth.update_password(&form.password).await?;

    Ok(Redirect::back())
}

/// Displays the confirm password page.
pub async fn show_confirm() -> Page {
    inertia::render("auth/ConfirmPassword", ())
}

/// Confirms the user's password.
pub async fn store_confirm(
    auth: Auth<User>,
    session: Session,
    Valid(form): Valid<ConfirmPassword>,
) -> laravel::Result<Redirect> {
    if !auth.check_password(&form.password).await? {
        invalid!(password => "The provided password is incorrect.");
    }

    laravel_breeze::confirm_password(&session);

    Ok(Redirect::intended(dashboard::show, ()))
}
