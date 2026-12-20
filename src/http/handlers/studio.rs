use laravel::config::Section;
use laravel::inertia::{self, Page, props};

use crate::config::services::Ollama;

pub async fn show(ollama: Section<Ollama>) -> Page {
    inertia::render("Studio", props! { model => ollama.model.clone() })
}
