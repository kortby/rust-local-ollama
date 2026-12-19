use laravel::config::Section;
use laravel::time::ExactDuration;

#[derive(Debug, Clone, Section)]
pub struct Sentry {
    #[env("SENTRY_DSN")]
    pub dsn: Option<String>,
}

#[derive(Debug, Clone, Section)]
pub struct Ollama {
    #[env("OLLAMA_URL", default = "http://127.0.0.1:11434")]
    pub url: String,
    #[env("OLLAMA_MODEL", default = "inkling-2-mini")]
    pub model: String,
    #[env("OLLAMA_TIMEOUT", seconds, default = 120)]
    pub timeout: ExactDuration,
}
