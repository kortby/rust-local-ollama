use laravel::config::Section;
use laravel::prelude::*;
use serde::Serialize;

use crate::config::services::Ollama;
use crate::services::ollama::{self, ChatMessage, ChatRole};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreChat {
    #[validate(required, min_items(1), max_items(100))]
    pub messages: Vec<ChatMessageInput>,
}

#[laravel::input]
pub struct ChatMessageInput {
    #[validate(one_of([ChatRole::User, ChatRole::Assistant]))]
    pub role: ChatRole,
    #[validate(required, max_length(16000))]
    pub content: String,
}

#[derive(Serialize)]
pub struct ChatResponse {
    pub reply: String,
    pub model: String,
}

pub async fn store(
    ollama_config: Section<Ollama>,
    Valid(input): Valid<StoreChat>,
) -> laravel::Result<Json<ChatResponse>> {
    let messages: Vec<ChatMessage> = input
        .messages
        .into_iter()
        .map(|message| ChatMessage {
            role: message.role,
            content: message.content,
        })
        .collect();

    let reply = ollama::chat(&ollama_config, &messages).await?;

    Ok(Json(ChatResponse {
        reply,
        model: ollama_config.model.clone(),
    }))
}
