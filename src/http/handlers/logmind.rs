use std::collections::{BTreeMap, BTreeSet, HashMap};

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::prelude::*;
use laravel::time::Timestamp;
use serde::Serialize;

use crate::config::services::Ollama;
use crate::jobs::resolve_ollama_config;
use crate::models::{
    ErrorGroup, InvestigationStatus, LogEntry, LogInvestigation, LogSeverity, LogSource,
    LogSourceStatus, TimelineBucket, User,
};

const MAX_EXPLORER_ENTRIES: u64 = 200;

#[laravel::query]
pub struct LogMindFilters {
    pub tab: Option<String>,
    pub q: Option<String>,
    pub severity: Option<LogSeverity>,
    pub service: Option<String>,
    pub source_id: Option<u64>,
    pub from: Option<String>,
    pub to: Option<String>,
    pub group_id: Option<u64>,
}

#[derive(Serialize)]
struct CorrelationSummary {
    group_id: u64,
    signature: String,
    service: Option<String>,
    severity: LogSeverity,
    occurrence_count: i64,
    basis: String,
    detail: String,
}

#[derive(Serialize)]
struct ErrorGroupView {
    id: u64,
    log_source_id: u64,
    source_name: String,
    fingerprint: String,
    signature: String,
    sample_message: String,
    severity: LogSeverity,
    service: Option<String>,
    occurrence_count: i64,
    first_seen_at: Option<Timestamp>,
    last_seen_at: Option<Timestamp>,
    is_spike: bool,
    spike_note: Option<String>,
    correlations: Vec<CorrelationSummary>,
    investigation_count: usize,
}

#[derive(Serialize)]
struct InvestigationEntryPreview {
    id: u64,
    line_number: i64,
    severity: LogSeverity,
    service: Option<String>,
    timestamp: Option<Timestamp>,
    message: String,
    raw_line: String,
}

#[derive(Serialize)]
struct InvestigationView {
    id: u64,
    error_group_id: u64,
    group_signature: String,
    group_service: Option<String>,
    fingerprint: String,
    model: String,
    status: InvestigationStatus,
    summary: Option<String>,
    symptoms: Vec<String>,
    root_causes: Vec<String>,
    confidence: Option<crate::models::ConfidenceLevel>,
    confidence_reason: Option<String>,
    supporting_entries: Vec<InvestigationEntryPreview>,
    next_steps: Vec<String>,
    possible_solutions: Vec<String>,
    occurrence_count_at_run: i64,
    current_fingerprint_total: i64,
    previous_investigation_count: usize,
    error_message: Option<String>,
    created_at: Timestamp,
}

#[derive(Serialize)]
struct OverviewStats {
    total_lines: i64,
    error_count: i64,
    warning_count: i64,
    info_count: i64,
    malformed_count: i64,
    source_count: usize,
    group_count: usize,
    spike_count: usize,
    timeline: Vec<TimelineBucket>,
}

pub async fn show(
    Authenticated(user): Authenticated<User>,
    default_ollama: Section<Ollama>,
    Query(filters): Query<LogMindFilters>,
) -> laravel::Result<Page> {
    let sources = LogSource::query()
        .filter(LogSource::user_id.eq(user.id))
        .order_by(LogSource::created_at.desc())
        .order_by(LogSource::id.desc())
        .get()
        .await?;

    let source_names: HashMap<u64, String> = sources
        .iter()
        .map(|source| (source.id, source.display_name.clone()))
        .collect();

    let groups = ErrorGroup::query()
        .filter(ErrorGroup::user_id.eq(user.id))
        .order_by(ErrorGroup::is_spike.desc())
        .order_by(ErrorGroup::occurrence_count.desc())
        .order_by(ErrorGroup::id.desc())
        .limit(100)
        .get()
        .await?;

    let group_map: HashMap<u64, &ErrorGroup> = groups.iter().map(|group| (group.id, group)).collect();

    let mut fingerprint_totals: HashMap<String, i64> = HashMap::new();
    for group in &groups {
        *fingerprint_totals
            .entry(group.fingerprint.clone())
            .or_insert(0) += group.occurrence_count;
    }

    let investigations = LogInvestigation::query()
        .filter(LogInvestigation::user_id.eq(user.id))
        .order_by(LogInvestigation::created_at.desc())
        .order_by(LogInvestigation::id.desc())
        .limit(50)
        .get()
        .await?;

    let mut group_investigation_counts: HashMap<u64, usize> = HashMap::new();
    let mut fp_investigation_counts: HashMap<String, usize> = HashMap::new();
    let mut evidence_ids: BTreeSet<u64> = BTreeSet::new();

    for inv in &investigations {
        *group_investigation_counts
            .entry(inv.error_group_id)
            .or_insert(0) += 1;
        *fp_investigation_counts
            .entry(inv.fingerprint.clone())
            .or_insert(0) += 1;
        for &entry_id in &inv.supporting_entry_ids.0 {
            evidence_ids.insert(entry_id);
        }
    }

    let evidence_map = load_evidence_entries(user.id, &evidence_ids).await?;
    let explorer_entries = load_explorer_entries(user.id, &filters).await?;

    let group_views: Vec<ErrorGroupView> = groups
        .iter()
        .map(|group| {
            let correlations = group
                .correlations
                .0
                .iter()
                .filter_map(|link| {
                    let neighbor = group_map.get(&link.group_id)?;
                    Some(CorrelationSummary {
                        group_id: neighbor.id,
                        signature: neighbor.signature.clone(),
                        service: neighbor.service.clone(),
                        severity: neighbor.severity,
                        occurrence_count: neighbor.occurrence_count,
                        basis: link.basis.clone(),
                        detail: link.detail.clone(),
                    })
                })
                .collect();

            ErrorGroupView {
                id: group.id,
                log_source_id: group.log_source_id,
                source_name: source_names
                    .get(&group.log_source_id)
                    .cloned()
                    .unwrap_or_else(|| "Deleted source".to_string()),
                fingerprint: group.fingerprint.clone(),
                signature: group.signature.clone(),
                sample_message: group.sample_message.clone(),
                severity: group.severity,
                service: group.service.clone(),
                occurrence_count: group.occurrence_count,
                first_seen_at: group.first_seen_at,
                last_seen_at: group.last_seen_at,
                is_spike: group.is_spike,
                spike_note: group.spike_note.clone(),
                correlations,
                investigation_count: group_investigation_counts
                    .get(&group.id)
                    .copied()
                    .unwrap_or(0),
            }
        })
        .collect();

    let investigation_views: Vec<InvestigationView> = investigations
        .iter()
        .map(|inv| {
            let group = group_map.get(&inv.error_group_id);
            let supporting_entries = inv
                .supporting_entry_ids
                .0
                .iter()
                .filter_map(|id| evidence_map.get(id).cloned())
                .map(|entry| InvestigationEntryPreview {
                    id: entry.id,
                    line_number: entry.line_number,
                    severity: entry.severity,
                    service: entry.service,
                    timestamp: entry.timestamp,
                    message: entry.message,
                    raw_line: entry.raw_line,
                })
                .collect();

            let total_for_fp = fp_investigation_counts
                .get(&inv.fingerprint)
                .copied()
                .unwrap_or(1);

            InvestigationView {
                id: inv.id,
                error_group_id: inv.error_group_id,
                group_signature: group
                    .map(|g| g.signature.clone())
                    .unwrap_or_else(|| "Archived group".to_string()),
                group_service: group.and_then(|g| g.service.clone()),
                fingerprint: inv.fingerprint.clone(),
                model: inv.model.clone(),
                status: inv.status,
                summary: inv.summary.clone(),
                symptoms: inv.symptoms.0.clone(),
                root_causes: inv.root_causes.0.clone(),
                confidence: inv.confidence,
                confidence_reason: inv.confidence_reason.clone(),
                supporting_entries,
                next_steps: inv.next_steps.0.clone(),
                possible_solutions: inv.possible_solutions.0.clone(),
                occurrence_count_at_run: inv.occurrence_count_at_run,
                current_fingerprint_total: fingerprint_totals
                    .get(&inv.fingerprint)
                    .copied()
                    .unwrap_or(inv.occurrence_count_at_run),
                previous_investigation_count: total_for_fp.saturating_sub(1),
                error_message: inv.error_message.clone(),
                created_at: inv.created_at,
            }
        })
        .collect();

    let overview = build_overview(&sources, &groups);
    let services: Vec<String> = sources
        .iter()
        .flat_map(|source| source.services.0.iter().cloned())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();

    let active_sources = sources
        .iter()
        .filter(|s| matches!(s.status, LogSourceStatus::Queued | LogSourceStatus::Ingesting))
        .count();
    let active_investigations = investigations
        .iter()
        .filter(|i| {
            matches!(
                i.status,
                InvestigationStatus::Pending | InvestigationStatus::Running
            )
        })
        .count();

    let ollama_config = resolve_ollama_config(user.id, &default_ollama).await?;

    Ok(inertia::render(
        "LogMind",
        props! {
            sources,
            overview,
            groups => group_views,
            entries => explorer_entries,
            investigations => investigation_views,
            services,
            activeCount => active_sources + active_investigations,
            settings => serde_json::json!({
                "ollamaUrl": ollama_config.url,
                "ollamaModel": ollama_config.model,
            }),
            filters => serde_json::json!({
                "tab": filters.tab,
                "q": filters.q,
                "severity": filters.severity,
                "service": filters.service,
                "source_id": filters.source_id,
                "from": filters.from,
                "to": filters.to,
                "group_id": filters.group_id,
            }),
        },
    ))
}

async fn load_evidence_entries(
    user_id: u64,
    ids: &BTreeSet<u64>,
) -> laravel::Result<HashMap<u64, LogEntry>> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }

    let id_vec: Vec<u64> = ids.iter().copied().collect();
    let rows = LogEntry::query()
        .filter(LogEntry::user_id.eq(user_id))
        .filter(LogEntry::id.is_in(id_vec))
        .get()
        .await?;

    Ok(rows.into_iter().map(|entry| (entry.id, entry)).collect())
}

async fn load_explorer_entries(
    user_id: u64,
    filters: &LogMindFilters,
) -> laravel::Result<Vec<LogEntry>> {
    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let service = filters
        .service
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty());
    let from_ts = filters.from.as_deref().and_then(parse_filter_timestamp);
    let to_ts = filters.to.as_deref().and_then(parse_filter_timestamp);

    LogEntry::query()
        .filter(LogEntry::user_id.eq(user_id))
        .when_some(filters.severity, |query, severity| {
            query.filter(LogEntry::severity.eq(severity))
        })
        .when_some(service, |query, svc| {
            query.filter(LogEntry::service.eq(svc))
        })
        .when_some(filters.source_id, |query, source_id| {
            query.filter(LogEntry::log_source_id.eq(source_id))
        })
        .when_some(filters.group_id, |query, group_id| {
            query.filter(LogEntry::error_group_id.eq(group_id))
        })
        .when_some(from_ts, |query, ts| {
            query.filter(LogEntry::timestamp.ge(ts))
        })
        .when_some(to_ts, |query, ts| {
            query.filter(LogEntry::timestamp.le(ts))
        })
        .when_some(search, |query, term| {
            query.filter(LogEntry::raw_line.contains(term))
        })
        .order_by(LogEntry::id.desc())
        .limit(MAX_EXPLORER_ENTRIES)
        .get()
        .await
}

fn parse_filter_timestamp(raw: &str) -> Option<Timestamp> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(ts) = trimmed.parse::<Timestamp>() {
        return Some(ts);
    }
    // HTML datetime-local sends `YYYY-MM-DDTHH:MM` without seconds or timezone.
    if trimmed.len() == 16 && trimmed.as_bytes()[10] == b'T' {
        return format!("{trimmed}:00Z").parse::<Timestamp>().ok();
    }
    None
}

fn build_overview(sources: &[LogSource], groups: &[ErrorGroup]) -> OverviewStats {
    let mut total_lines = 0;
    let mut error_count = 0;
    let mut warning_count = 0;
    let mut info_count = 0;
    let mut malformed_count = 0;
    let mut merged_timeline: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();

    for source in sources {
        total_lines += source.total_lines;
        error_count += source.error_count;
        warning_count += source.warning_count;
        info_count += source.info_count;
        malformed_count += source.malformed_count;

        for point in &source.timeline.0 {
            let entry = merged_timeline
                .entry(point.bucket.clone())
                .or_insert((0, 0, 0));
            entry.0 += point.errors;
            entry.1 += point.warnings;
            entry.2 += point.info;
        }
    }

    let mut timeline: Vec<TimelineBucket> = merged_timeline
        .into_iter()
        .map(|(bucket, (errors, warnings, info))| TimelineBucket {
            bucket,
            errors,
            warnings,
            info,
        })
        .collect();
    if timeline.len() > 40 {
        timeline.drain(0..timeline.len() - 40);
    }

    OverviewStats {
        total_lines,
        error_count,
        warning_count,
        info_count,
        malformed_count,
        source_count: sources.len(),
        group_count: groups.len(),
        spike_count: groups.iter().filter(|g| g.is_spike).count(),
        timeline,
    }
}
