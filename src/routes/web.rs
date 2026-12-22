use laravel::auth::Authenticate;
use laravel::http::middleware::LimitUploads;
use laravel::prelude::*;

use crate::http::handlers::{
    action_items, chat, dashboard, inkling_organizations, inklings, log_investigations,
    log_sources, logmind, logmind_settings, profile, studio, studio_critiques, studio_rewrites,
    welcome,
};

pub fn routes(route: &mut Router) {
    route.get("/", welcome::show);

    route
        .middleware(Authenticate)
        // .middleware(RequireVerifiedEmail)
        .group(|route| {
            route.get("/dashboard", dashboard::show);
            route.post("/chat", chat::store);

            route.get("/vault", inklings::index);
            route.post("/vault", inklings::store);
            route.delete("/vault/{inkling}", inklings::destroy);
            route.post("/vault/{inkling}/organize", inkling_organizations::store);

            route.get("/studio", studio::show);
            route.post("/studio/rewrites", studio_rewrites::store);
            route.post("/studio/critiques", studio_critiques::store);

            route.get("/logmind", logmind::show);
            route
                .post("/logmind/sources", log_sources::store)
                .middleware(LimitUploads::megabytes(100));
            route.delete("/logmind/sources/{log_source}", log_sources::destroy);
            route.post(
                "/logmind/groups/{error_group}/investigations",
                log_investigations::store,
            );
            route.delete(
                "/logmind/investigations/{log_investigation}",
                log_investigations::destroy,
            );
            route.get("/logmind/ollama/status", logmind_settings::status);
            route.patch("/logmind/settings", logmind_settings::update);

            route.patch("/action-items/{action_item}", action_items::update);
            route.delete("/action-items/{action_item}", action_items::destroy);
        });

    route.middleware(Authenticate).group(|route| {
        route.get("/profile", profile::edit);
        route.patch("/profile", profile::update);
        route.delete("/profile", profile::destroy);
    });

    crate::routes::auth::routes(route);

    route.fallback(async || laravel::abort(404));
}
