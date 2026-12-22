use laravel::config::Section;
use laravel::model::update;
use laravel::queue::{Queueable, job};

use crate::config::services::Ollama;
use crate::models::{
    ErrorGroup, InvestigationStatus, LogEntry, LogInvestigation, LogMindSetting,
};
use crate::services::ollama::{self, EvidenceEntry, InvestigationInput};

const MAX_PRIMARY_EVIDENCE: u64 = 15;
const MAX_CORRELATED_EVIDENCE: u64 = 10;

#[derive(Queueable)]
pub struct RunLogInvestigation {
    pub investigation_id: u64,
}

#[job]
impl RunLogInvestigation {
    pub async fn handle(self, default_ollama: Section<Ollama>) -> laravel::Result<()> {
        let Some(mut investigation) = LogInvestigation::find(self.investigation_id).await? else {
            return Ok(());
        };

        let Some(group) = ErrorGroup::find(investigation.error_group_id).await? else {
            update!(investigation {
                status: InvestigationStatus::Failed,
                error_message: Some("The associated error group no longer exists.".to_string()),
            })
            .await?;
            return Ok(());
        };

        let effective_config = resolve_ollama_config(investigation.user_id, &default_ollama).await?;

        update!(investigation {
            status: InvestigationStatus::Running,
            model: effective_config.model.clone(),
            error_message: None::<String>,
        })
        .await?;

        let input = build_investigation_input(&group).await?;

        let report = match ollama::investigate_logs(&effective_config, &input).await {
            Ok(report) => report,
            Err(error) => {
                update!(investigation {
                    status: InvestigationStatus::Failed,
                    error_message: Some(error.to_string()),
                })
                .await?;
                return Err(error.into());
            }
        };

        update!(investigation {
            status: InvestigationStatus::Ready,
            summary: Some(report.summary),
            symptoms: report.symptoms,
            root_causes: report.root_causes,
            confidence: Some(report.confidence),
            confidence_reason: Some(report.confidence_reason),
            supporting_entry_ids: report.supporting_entry_ids,
            next_steps: report.next_steps,
            possible_solutions: report.possible_solutions,
            error_message: None::<String>,
        })
        .await?;

        Ok(())
    }

    pub async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        let Some(mut investigation) = LogInvestigation::find(self.investigation_id).await? else {
            return Ok(());
        };

        update!(investigation {
            status: InvestigationStatus::Failed,
            error_message: Some(error.to_string()),
        })
        .await?;

        Ok(())
    }
}

pub async fn resolve_ollama_config(user_id: u64, fallback: &Ollama) -> laravel::Result<Ollama> {
    let saved = LogMindSetting::query()
        .filter(LogMindSetting::user_id.eq(user_id))
        .first()
        .await?;

    Ok(match saved {
        Some(setting) => Ollama {
            url: setting.ollama_url,
            model: setting.ollama_model,
            timeout: fallback.timeout,
        },
        None => fallback.clone(),
    })
}

async fn build_investigation_input(group: &ErrorGroup) -> laravel::Result<InvestigationInput> {
    let primary_entries = LogEntry::query()
        .filter(LogEntry::error_group_id.eq(group.id))
        .order_by(LogEntry::timestamp.desc())
        .order_by(LogEntry::id.desc())
        .limit(MAX_PRIMARY_EVIDENCE)
        .get()
        .await?;

    let mut evidence: Vec<EvidenceEntry> = primary_entries
        .into_iter()
        .map(|entry| EvidenceEntry {
            id: entry.id,
            severity: format!("{:?}", entry.severity).to_lowercase(),
            service: entry.service,
            timestamp: entry.timestamp.map(|ts| ts.to_string()),
            message: entry.message,
            is_correlated: false,
        })
        .collect();

    let mut correlations_text = Vec::new();
    let mut correlated_remaining = MAX_CORRELATED_EVIDENCE;

    for link in group.correlations.0.iter().take(4) {
        let Some(neighbor) = ErrorGroup::find(link.group_id).await? else {
            continue;
        };

        correlations_text.push(format!(
            "[{}] {} ({} occurrences, {} — {})",
            neighbor.service.as_deref().unwrap_or("unknown"),
            neighbor.signature,
            neighbor.occurrence_count,
            link.basis,
            link.detail,
        ));

        if correlated_remaining > 0 {
            let take = correlated_remaining.min(3);
            let neighbor_entries = LogEntry::query()
                .filter(LogEntry::error_group_id.eq(neighbor.id))
                .order_by(LogEntry::timestamp.desc())
                .order_by(LogEntry::id.desc())
                .limit(take)
                .get()
                .await?;

            correlated_remaining -= neighbor_entries.len() as u64;

            for entry in neighbor_entries {
                evidence.push(EvidenceEntry {
                    id: entry.id,
                    severity: format!("{:?}", entry.severity).to_lowercase(),
                    service: entry.service,
                    timestamp: entry.timestamp.map(|ts| ts.to_string()),
                    message: entry.message,
                    is_correlated: true,
                });
            }
        }
    }

    Ok(InvestigationInput {
        signature: group.signature.clone(),
        severity: format!("{:?}", group.severity).to_lowercase(),
        service: group.service.clone(),
        occurrence_count: group.occurrence_count,
        spike_note: group.spike_note.clone(),
        correlations: correlations_text,
        evidence,
    })
}
