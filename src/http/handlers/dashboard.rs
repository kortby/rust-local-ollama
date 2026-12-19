//! The logged-in user's home page.

use laravel::config::Section;
use laravel::inertia::{self, Page, props};

use crate::config::services::Ollama;

/// Displays the dashboard.
#[laravel::auth::page(home)]
pub async fn show(ollama: Section<Ollama>) -> Page {
    inertia::render("Dashboard", props! { model => ollama.model.clone() })
}
