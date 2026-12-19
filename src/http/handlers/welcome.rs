//! The welcome page.

use laravel::inertia::{self, Page, props};

/// Displays the welcome page.
pub async fn show() -> Page {
    inertia::render(
        "Welcome",
        props! {
            canLogin => true,
            canRegister => true,
            laravelVersion => laravel::VERSION,
        },
    )
}
