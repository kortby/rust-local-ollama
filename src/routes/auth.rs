//! The routes that log users in, sign them up, reset and confirm their passwords, and verify
//! their email addresses.

use laravel::auth::{Authenticate, RedirectIfAuthenticated};
use laravel::http::middleware::Throttle;
use laravel::prelude::*;

use crate::http::handlers::{passwords, registrations, sessions, verification};

pub fn routes(route: &mut Router) {
    route.middleware(RedirectIfAuthenticated).group(|route| {
        route.get("/register", registrations::create);
        route.post("/register", registrations::store);

        route.get("/login", sessions::create);
        route.post("/login", sessions::store);

        route.get("/forgot-password", passwords::show_forgot_password);
        route.post("/forgot-password", passwords::send_reset_link);

        route.get("/reset-password/{token}", passwords::show_reset_password);
        route.post("/reset-password", passwords::reset_password);
    });

    route.middleware(Authenticate).group(|route| {
        route.get("/verify-email", verification::notice);
        route
            .get("/verify-email/{id}/{hash}", verification::verify)
            .middleware(Throttle::per_minute(6).bucket("verification-verify"));
        route
            .post("/email/verification-notification", verification::resend)
            .middleware(Throttle::per_minute(6).bucket("verification-resend"));

        route.get("/confirm-password", passwords::show_confirm);
        route.post("/confirm-password", passwords::store_confirm);

        route.put("/password", passwords::update);

        route.post("/logout", sessions::destroy);
    });
}
