use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use laravel::db::{self, values};
use laravel::model::{create, update};
use laravel::queue::{Queueable, job};
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::time::Timestamp;

use crate::models::{
    ErrorGroup, GroupCorrelation, LogSeverity, LogSource, LogSourceStatus,
};
use crate::services::log_parser::{self, ErrorGroupAccumulator, ParsedLogLine};

const MAX_LINE_BYTES: usize = 16 * 1024;
const INSERT_BATCH_SIZE: usize = 200;

#[derive(Queueable)]
pub struct IngestLogFile {
    pub log_source_id: u64,
}

struct PendingEntry {
    line_number: i64,
    parsed: ParsedLogLine,
    group_fingerprint: Option<String>,
}

#[job]
impl IngestLogFile {
    pub async fn handle(self) -> laravel::Result<()> {
        let Some(mut source) = LogSource::find(self.log_source_id).await? else {
            return Ok(());
        };

        update!(source {
            status: LogSourceStatus::Ingesting,
            bytes_processed: 0_i64,
            total_lines: 0_i64,
            error_count: 0_i64,
            warning_count: 0_i64,
            info_count: 0_i64,
            malformed_count: 0_i64,
            error_message: None::<String>,
        })
        .await?;

        if let Err(error) = process_source(&mut source).await {
            update!(source {
                status: LogSourceStatus::Failed,
                error_message: Some(error.to_string()),
            })
            .await?;

            return Err(error);
        }

        Ok(())
    }

    pub async fn failed(self, error: &laravel::Error) -> laravel::Result<()> {
        let Some(mut source) = LogSource::find(self.log_source_id).await? else {
            return Ok(());
        };

        update!(source {
            status: LogSourceStatus::Failed,
            error_message: Some(error.to_string()),
        })
        .await?;

        Ok(())
    }
}

async fn process_source(source: &mut LogSource) -> laravel::Result<()> {
    let mut file = storage::read_stream(&source.stored_path).await?;

    let mut buffer: Vec<u8> = Vec::with_capacity(8192);
    let mut batch: Vec<PendingEntry> = Vec::with_capacity(INSERT_BATCH_SIZE);
    let mut groups: HashMap<String, ErrorGroupAccumulator> = HashMap::new();
    let mut group_ids: HashMap<String, u64> = HashMap::new();
    let mut services: BTreeSet<String> = BTreeSet::new();
    let mut timeline_buckets: BTreeMap<i64, (i64, i64, i64)> = BTreeMap::new();

    let mut bytes_processed: i64 = 0;
    let mut total_lines: i64 = 0;
    let mut error_count: i64 = 0;
    let mut warning_count: i64 = 0;
    let mut info_count: i64 = 0;
    let mut malformed_count: i64 = 0;

    while let Some(chunk) = file.stream.try_next().await? {
        bytes_processed += chunk.len() as i64;

        for &byte in chunk.iter() {
            if byte == b'\n' {
                let raw_line = decode_line(&mut buffer);
                if !raw_line.trim().is_empty() {
                    total_lines += 1;
                    record_line(
                        raw_line,
                        total_lines,
                        &mut batch,
                        &mut groups,
                        &mut services,
                        &mut timeline_buckets,
                        &mut error_count,
                        &mut warning_count,
                        &mut info_count,
                        &mut malformed_count,
                    );

                    if batch.len() >= INSERT_BATCH_SIZE {
                        flush_batch(source, &mut batch, &groups, &mut group_ids).await?;
                        update!(source {
                            bytes_processed: bytes_processed,
                            total_lines: total_lines,
                            error_count: error_count,
                            warning_count: warning_count,
                            info_count: info_count,
                            malformed_count: malformed_count,
                        })
                        .await?;
                    }
                }
            } else if byte != b'\r' && buffer.len() < MAX_LINE_BYTES {
                buffer.push(byte);
            }
        }
    }

    if !buffer.is_empty() {
        let raw_line = decode_line(&mut buffer);
        if !raw_line.trim().is_empty() {
            total_lines += 1;
            record_line(
                raw_line,
                total_lines,
                &mut batch,
                &mut groups,
                &mut services,
                &mut timeline_buckets,
                &mut error_count,
                &mut warning_count,
                &mut info_count,
                &mut malformed_count,
            );
        }
    }

    if !batch.is_empty() {
        flush_batch(source, &mut batch, &groups, &mut group_ids).await?;
    }

    finalize_groups(source, &groups, &group_ids).await?;

    let service_list: Vec<String> = services.into_iter().take(100).collect();
    let timeline = log_parser::build_timeline(&timeline_buckets);

    update!(source {
        status: LogSourceStatus::Ready,
        bytes_processed: bytes_processed.max(source.byte_size),
        total_lines: total_lines,
        error_count: error_count,
        warning_count: warning_count,
        info_count: info_count,
        malformed_count: malformed_count,
        services: service_list,
        timeline: timeline,
        error_message: None::<String>,
        ingested_at: Some(laravel::now().timestamp()),
    })
    .await?;

    Ok(())
}

fn decode_line(buffer: &mut Vec<u8>) -> String {
    let text = String::from_utf8_lossy(buffer).into_owned();
    buffer.clear();
    text
}

#[allow(clippy::too_many_arguments)]
fn record_line(
    raw_line: String,
    line_number: i64,
    batch: &mut Vec<PendingEntry>,
    groups: &mut HashMap<String, ErrorGroupAccumulator>,
    services: &mut BTreeSet<String>,
    timeline_buckets: &mut BTreeMap<i64, (i64, i64, i64)>,
    error_count: &mut i64,
    warning_count: &mut i64,
    info_count: &mut i64,
    malformed_count: &mut i64,
) {
    let parsed = log_parser::parse_line(&raw_line);

    if let Some(service) = &parsed.service {
        services.insert(service.clone());
    }

    if parsed.is_malformed {
        *malformed_count += 1;
    }

    match parsed.severity {
        LogSeverity::Error => *error_count += 1,
        LogSeverity::Warning => *warning_count += 1,
        LogSeverity::Info => *info_count += 1,
        LogSeverity::Debug | LogSeverity::Unknown => {}
    }

    if let Some(ts) = parsed.timestamp {
        let minute = ts.as_second().div_euclid(60);
        let bucket = timeline_buckets.entry(minute).or_insert((0, 0, 0));
        match parsed.severity {
            LogSeverity::Error => bucket.0 += 1,
            LogSeverity::Warning => bucket.1 += 1,
            LogSeverity::Info => bucket.2 += 1,
            LogSeverity::Debug | LogSeverity::Unknown => {}
        }
    }

    let group_fingerprint = if matches!(parsed.severity, LogSeverity::Error | LogSeverity::Warning) {
        let signature = log_parser::normalize_signature(&parsed.message);
        let fp = log_parser::fingerprint(parsed.severity, parsed.service.as_deref(), &signature);

        let entry = groups.entry(fp.clone()).or_insert_with(|| ErrorGroupAccumulator {
            fingerprint: fp.clone(),
            signature,
            sample_message: parsed.message.clone(),
            severity: parsed.severity,
            service: parsed.service.clone(),
            occurrence_count: 0,
            first_seen_at: parsed.timestamp,
            last_seen_at: parsed.timestamp,
            minute_buckets: BTreeMap::new(),
            trace_ids: HashSet::new(),
            request_ids: HashSet::new(),
        });

        entry.occurrence_count += 1;

        if let Some(ts) = parsed.timestamp {
            entry.first_seen_at = Some(match entry.first_seen_at {
                Some(existing) if existing <= ts => existing,
                _ => ts,
            });
            entry.last_seen_at = Some(match entry.last_seen_at {
                Some(existing) if existing >= ts => existing,
                _ => ts,
            });
            let minute = ts.as_second().div_euclid(60);
            *entry.minute_buckets.entry(minute).or_insert(0) += 1;
        }

        if let Some(trace_id) = &parsed.trace_id
            && entry.trace_ids.len() < 100
        {
            entry.trace_ids.insert(trace_id.clone());
        }
        if let Some(request_id) = &parsed.request_id
            && entry.request_ids.len() < 100
        {
            entry.request_ids.insert(request_id.clone());
        }

        Some(fp)
    } else {
        None
    };

    batch.push(PendingEntry {
        line_number,
        parsed,
        group_fingerprint,
    });
}

async fn flush_batch(
    source: &LogSource,
    batch: &mut Vec<PendingEntry>,
    groups: &HashMap<String, ErrorGroupAccumulator>,
    group_ids: &mut HashMap<String, u64>,
) -> laravel::Result<()> {
    for entry in batch.iter() {
        if let Some(fp) = &entry.group_fingerprint
            && !group_ids.contains_key(fp)
            && let Some(acc) = groups.get(fp)
        {
            let created = create!(ErrorGroup {
                user_id: source.user_id,
                log_source_id: source.id,
                fingerprint: acc.fingerprint.clone(),
                signature: acc.signature.clone(),
                sample_message: acc.sample_message.clone(),
                severity: acc.severity,
                service: acc.service.clone(),
                occurrence_count: acc.occurrence_count,
                first_seen_at: acc.first_seen_at,
                last_seen_at: acc.last_seen_at,
            })
            .await?;

            group_ids.insert(fp.clone(), created.id);
        }
    }

    let now: Timestamp = laravel::now().timestamp();
    let rows: Vec<_> = batch
        .drain(..)
        .map(|entry| {
            let group_id = entry
                .group_fingerprint
                .as_deref()
                .and_then(|fp| group_ids.get(fp).copied());

            values! {
                user_id: source.user_id,
                log_source_id: source.id,
                error_group_id: group_id,
                line_number: entry.line_number,
                severity: severity_str(entry.parsed.severity),
                service: entry.parsed.service,
                timestamp: entry.parsed.timestamp,
                message: entry.parsed.message,
                raw_line: entry.parsed.raw_line,
                trace_id: entry.parsed.trace_id,
                request_id: entry.parsed.request_id,
                is_malformed: entry.parsed.is_malformed,
                created_at: now,
                updated_at: now,
            }
        })
        .collect();

    if !rows.is_empty() {
        db::table("log_entries").insert(rows).await?;
    }

    Ok(())
}

async fn finalize_groups(
    _source: &LogSource,
    groups: &HashMap<String, ErrorGroupAccumulator>,
    group_ids: &HashMap<String, u64>,
) -> laravel::Result<()> {
    let acc_list: Vec<ErrorGroupAccumulator> = groups.values().cloned().collect();
    let correlations = log_parser::compute_correlations(&acc_list, group_ids);

    for acc in &acc_list {
        let Some(&id) = group_ids.get(&acc.fingerprint) else {
            continue;
        };
        let Some(mut group) = ErrorGroup::find(id).await? else {
            continue;
        };

        let (is_spike, spike_note) = log_parser::detect_spike(acc);
        let group_correlations: Vec<GroupCorrelation> = correlations
            .get(&acc.fingerprint)
            .cloned()
            .unwrap_or_default()
            .into_iter()
            .map(|(group_id, basis, detail)| GroupCorrelation {
                group_id,
                basis,
                detail,
            })
            .collect();

        update!(group {
            occurrence_count: acc.occurrence_count,
            first_seen_at: acc.first_seen_at,
            last_seen_at: acc.last_seen_at,
            is_spike: is_spike,
            spike_note: spike_note,
            correlations: group_correlations,
        })
        .await?;
    }

    Ok(())
}

fn severity_str(severity: LogSeverity) -> &'static str {
    match severity {
        LogSeverity::Error => "error",
        LogSeverity::Warning => "warning",
        LogSeverity::Info => "info",
        LogSeverity::Debug => "debug",
        LogSeverity::Unknown => "unknown",
    }
}
