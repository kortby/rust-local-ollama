use laravel::config::Section;
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};

use crate::config::services::Ollama;
use crate::models::{ActionItem, Inkling, InklingStatus};
use crate::services::ollama;

#[derive(Queueable)]
pub struct OrganizeInkling {
    pub inkling_id: u64,
}

#[job]
impl OrganizeInkling {
    pub async fn handle(self, ollama_config: Section<Ollama>) -> laravel::Result<()> {
        let Some(mut inkling) = Inkling::find(self.inkling_id).await? else {
            return Ok(());
        };

        update!(inkling {
            status: InklingStatus::Processing,
            error_message: None::<String>,
        })
        .await?;

        let organized = match ollama::organize(&ollama_config, &inkling.raw_content).await {
            Ok(organized) => organized,
            Err(error) => {
                update!(inkling {
                    status: InklingStatus::Failed,
                    error_message: Some(error.to_string()),
                })
                .await?;

                return Err(error.into());
            }
        };

        ActionItem::query()
            .filter(ActionItem::inkling_id.eq(inkling.id))
            .delete()
            .await?;

        for item in organized.action_items {
            create!(ActionItem {
                user_id: inkling.user_id,
                inkling_id: inkling.id,
                title: item.title,
                due_hint: item.due_hint,
            })
            .await?;
        }

        update!(inkling {
            status: InklingStatus::Ready,
            title: Some(organized.title),
            summary: Some(organized.summary),
            kind: Some(organized.kind),
            tags: organized.tags,
            entities: organized.entities,
            error_message: None::<String>,
            organized_at: Some(laravel::now().timestamp()),
        })
        .await?;

        Ok(())
    }

    pub async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        let Some(mut inkling) = Inkling::find(self.inkling_id).await? else {
            return Ok(());
        };

        update!(inkling {
            status: InklingStatus::Failed,
            error_message: Some(error.to_string()),
        })
        .await?;

        Ok(())
    }
}
