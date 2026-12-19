//! Verifies users' email addresses.

use laravel::auth::{EmailVerification, MustVerifyEmail};
use laravel::inertia;
use laravel::prelude::*;

use crate::http::handlers::dashboard;
use crate::models::User;

/// Displays the email verification prompt.
#[laravel::auth::page(verification_notice)]
pub async fn notice(user: Authenticated<User>) -> Response {
    if user.has_verified_email() {
        return Redirect::intended(dashboard::show, ()).into_response();
    }

    inertia::render("auth/VerifyEmail", ()).into_response()
}

/// Sends a new email verification link.
pub async fn resend(user: Authenticated<User>, verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    if user.has_verified_email() {
        return Ok(Redirect::intended(dashboard::show, ()));
    }

    verification.send_link(&user).await?;

    Ok(Redirect::back().with("status", "verification-link-sent"))
}

/// Marks the logged-in user's email address as verified.
#[laravel::auth::page(verify_email)]
pub async fn verify(verification: EmailVerification<User>) -> laravel::Result<Redirect> {
    verification.verify().await?;

    Ok(Redirect::intended(dashboard::show, ()))
}
