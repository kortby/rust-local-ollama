use std::collections::{BTreeMap, HashMap, HashSet};

use laravel::time::Timestamp;
use serde_json::Value;

use crate::models::{LogSeverity, TimelineBucket};

const MAX_MESSAGE_LEN: usize = 2000;
const MAX_RAW_LINE_LEN: usize = 4000;

#[derive(Debug, Clone)]
pub struct ParsedLogLine {
    pub severity: LogSeverity,
    pub service: Option<String>,
    pub timestamp: Option<Timestamp>,
    pub message: String,
    pub raw_line: String,
    pub trace_id: Option<String>,
    pub request_id: Option<String>,
    pub is_malformed: bool,
}

#[derive(Debug, Clone)]
pub struct ErrorGroupAccumulator {
    pub fingerprint: String,
    pub signature: String,
    pub sample_message: String,
    pub severity: LogSeverity,
    pub service: Option<String>,
    pub occurrence_count: i64,
    pub first_seen_at: Option<Timestamp>,
    pub last_seen_at: Option<Timestamp>,
    pub minute_buckets: BTreeMap<i64, i64>,
    pub trace_ids: HashSet<String>,
    pub request_ids: HashSet<String>,
}

pub fn parse_line(raw: &str) -> ParsedLogLine {
    let trimmed = raw.trim();
    let truncated_raw = truncate_chars(trimmed, MAX_RAW_LINE_LEN);

    if trimmed.starts_with('{') {
        return parse_json_line(trimmed, truncated_raw);
    }

    parse_text_line(trimmed, truncated_raw)
}

fn parse_json_line(trimmed: &str, raw_line: String) -> ParsedLogLine {
    let Ok(value) = serde_json::from_str::<Value>(trimmed) else {
        let severity = detect_severity(trimmed);
        return ParsedLogLine {
            severity: if severity == LogSeverity::Unknown {
                LogSeverity::Unknown
            } else {
                severity
            },
            service: None,
            timestamp: extract_leading_timestamp(trimmed),
            message: truncate_chars(trimmed, MAX_MESSAGE_LEN),
            raw_line,
            trace_id: extract_kv_value(trimmed, &["trace_id", "traceId", "trace"]),
            request_id: extract_kv_value(trimmed, &["request_id", "requestId", "req_id"]),
            is_malformed: true,
        };
    };

    let severity = first_str(&value, &["level", "severity", "lvl", "log_level"])
        .map(parse_severity_token)
        .unwrap_or_else(|| {
            if value.get("error").is_some() || value.get("err").is_some() {
                LogSeverity::Error
            } else {
                LogSeverity::Unknown
            }
        });

    let service = first_str(&value, &["service", "logger", "app", "component", "source"])
        .map(|s| truncate_chars(s.trim(), 100));

    let timestamp =
        first_str(&value, &["timestamp", "time", "ts", "@timestamp", "datetime"])
            .and_then(parse_timestamp_str);

    let message = first_str(&value, &["message", "msg", "error", "err", "detail"])
        .map(|s| truncate_chars(s.trim(), MAX_MESSAGE_LEN))
        .unwrap_or_else(|| truncate_chars(trimmed, MAX_MESSAGE_LEN));

    let trace_id = first_str(&value, &["trace_id", "traceId", "trace"])
        .map(|s| truncate_chars(s.trim(), 128));
    let request_id = first_str(&value, &["request_id", "requestId", "req_id", "reqId"])
        .map(|s| truncate_chars(s.trim(), 128));

    ParsedLogLine {
        severity,
        service,
        timestamp,
        message,
        raw_line,
        trace_id,
        request_id,
        is_malformed: false,
    }
}

fn parse_text_line(trimmed: &str, raw_line: String) -> ParsedLogLine {
    let timestamp = extract_leading_timestamp(trimmed);
    let severity = detect_severity(trimmed);
    let service = extract_service(trimmed);
    let trace_id = extract_kv_value(trimmed, &["trace_id", "traceId"]);
    let request_id = extract_kv_value(trimmed, &["request_id", "requestId", "req_id"]);

    let is_malformed = severity == LogSeverity::Unknown && timestamp.is_none() && trimmed.len() > 2;
    let message = strip_leading_metadata(trimmed);

    ParsedLogLine {
        severity,
        service,
        timestamp,
        message: truncate_chars(message.trim(), MAX_MESSAGE_LEN),
        raw_line,
        trace_id,
        request_id,
        is_malformed,
    }
}

pub fn normalize_signature(message: &str) -> String {
    let mut normalized = String::with_capacity(message.len().min(256));

    for token in message.split_whitespace() {
        if !normalized.is_empty() {
            normalized.push(' ');
        }

        let trimmed = token.trim_matches(|ch: char| matches!(ch, ',' | ';' | '(' | ')' | '[' | ']'));
        let lower = trimmed.to_ascii_lowercase();

        let replacement = if is_uuid(trimmed) {
            "<uuid>"
        } else if is_ipv4(trimmed) {
            "<ip>"
        } else if parse_timestamp_str(trimmed).is_some() {
            "<ts>"
        } else if is_hex_id(trimmed) {
            "<hex>"
        } else if is_number_or_duration(trimmed) {
            "<num>"
        } else if let Some((key, val)) = trimmed.split_once('=') {
            if is_variable_value(val) {
                normalized.push_str(&key.to_ascii_lowercase());
                normalized.push_str("=<val>");
                continue;
            } else {
                &lower
            }
        } else {
            &lower
        };

        normalized.push_str(replacement);
        if normalized.len() >= 240 {
            break;
        }
    }

    if normalized.is_empty() {
        "empty message".to_string()
    } else {
        normalized
    }
}

pub fn fingerprint(severity: LogSeverity, service: Option<&str>, signature: &str) -> String {
    let sev = match severity {
        LogSeverity::Error => "error",
        LogSeverity::Warning => "warning",
        LogSeverity::Info => "info",
        LogSeverity::Debug => "debug",
        LogSeverity::Unknown => "unknown",
    };

    let mut hash: u64 = 0xcbf29ce484222325;
    for part in [sev, "|", service.unwrap_or(""), "|", signature] {
        for byte in part.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
    }

    format!("{hash:016x}")
}

pub fn detect_spike(acc: &ErrorGroupAccumulator) -> (bool, Option<String>) {
    if acc.occurrence_count < 3 || acc.minute_buckets.len() < 2 {
        return (false, None);
    }

    let total: i64 = acc.minute_buckets.values().copied().sum();
    let max_bucket = acc.minute_buckets.values().copied().max().unwrap_or(0);
    let bucket_count = acc.minute_buckets.len() as f64;
    let avg = (total as f64) / bucket_count;

    if max_bucket >= 3 && (max_bucket as f64) >= avg * 2.5 {
        let ratio = (max_bucket as f64) / avg.max(1.0);
        return (
            true,
            Some(format!(
                "Peak {max_bucket}/min ({ratio:.1}× average across {} min)",
                acc.minute_buckets.len()
            )),
        );
    }

    (false, None)
}

pub fn build_timeline(buckets: &BTreeMap<i64, (i64, i64, i64)>) -> Vec<TimelineBucket> {
    let mut entries: Vec<TimelineBucket> = buckets
        .iter()
        .map(|(minute, (errors, warnings, info))| {
            let label = Timestamp::from_second(minute * 60)
                .map(|ts| ts.to_string())
                .unwrap_or_else(|_| format!("{minute}"));
            TimelineBucket {
                bucket: label,
                errors: *errors,
                warnings: *warnings,
                info: *info,
            }
        })
        .collect();

    if entries.len() > 60 {
        entries.drain(0..entries.len() - 60);
    }

    entries
}

pub fn compute_correlations(
    groups: &[ErrorGroupAccumulator],
    group_ids: &HashMap<String, u64>,
) -> HashMap<String, Vec<(u64, String, String)>> {
    let mut result: HashMap<String, Vec<(u64, String, String)>> = HashMap::new();

    for (i, left) in groups.iter().enumerate() {
        let mut links = Vec::new();

        for (j, right) in groups.iter().enumerate() {
            if i == j {
                continue;
            }
            let Some(&right_id) = group_ids.get(&right.fingerprint) else {
                continue;
            };

            let shared_traces = left.trace_ids.intersection(&right.trace_ids).count();
            let shared_requests = left.request_ids.intersection(&right.request_ids).count();

            if shared_traces > 0 || shared_requests > 0 {
                let detail = if shared_traces > 0 {
                    format!(
                        "{shared_traces} shared trace {}",
                        if shared_traces == 1 { "ID" } else { "IDs" }
                    )
                } else {
                    format!(
                        "{shared_requests} shared request {}",
                        if shared_requests == 1 { "ID" } else { "IDs" }
                    )
                };
                links.push((right_id, "shared_identifier".to_string(), detail));
                continue;
            }

            if let (Some(l_first), Some(l_last), Some(r_first), Some(r_last)) = (
                left.first_seen_at,
                left.last_seen_at,
                right.first_seen_at,
                right.last_seen_at,
            ) {
                let l_start = l_first.as_second();
                let l_end = l_last.as_second();
                let r_start = r_first.as_second();
                let r_end = r_last.as_second();

                let gap = if l_end < r_start {
                    r_start - l_end
                } else if r_end < l_start {
                    l_start - r_end
                } else {
                    0
                };

                if gap <= 120 {
                    let services_note = match (&left.service, &right.service) {
                        (Some(a), Some(b)) if a != b => format!(" across {a} and {b}"),
                        _ => String::new(),
                    };
                    let detail = if gap == 0 {
                        format!("Overlapping time window{services_note}")
                    } else {
                        format!("Within {gap}s{services_note}")
                    };
                    links.push((right_id, "time_window".to_string(), detail));
                }
            }
        }

        links.sort_by(|a, b| {
            let a_rank = usize::from(a.1 != "shared_identifier");
            let b_rank = usize::from(b.1 != "shared_identifier");
            a_rank.cmp(&b_rank).then_with(|| a.0.cmp(&b.0))
        });
        links.truncate(4);
        result.insert(left.fingerprint.clone(), links);
    }

    result
}

fn first_str<'a>(value: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|key| value.get(*key).and_then(Value::as_str))
}

fn parse_severity_token(raw: &str) -> LogSeverity {
    match raw.trim().to_ascii_lowercase().as_str() {
        "error" | "err" | "fatal" | "crit" | "critical" | "panic" | "severe" => LogSeverity::Error,
        "warn" | "warning" => LogSeverity::Warning,
        "info" | "information" | "notice" => LogSeverity::Info,
        "debug" | "trace" => LogSeverity::Debug,
        _ => LogSeverity::Unknown,
    }
}

fn detect_severity(line: &str) -> LogSeverity {
    let upper = line.to_ascii_uppercase();
    for token in upper.split(|ch: char| !ch.is_ascii_alphabetic()) {
        match token {
            "ERROR" | "FATAL" | "CRITICAL" | "CRIT" | "PANIC" => return LogSeverity::Error,
            "WARN" | "WARNING" => return LogSeverity::Warning,
            "INFO" => return LogSeverity::Info,
            "DEBUG" | "TRACE" => return LogSeverity::Debug,
            _ => continue,
        }
    }

    LogSeverity::Unknown
}

fn extract_service(line: &str) -> Option<String> {
    if let Some(val) = extract_kv_value(line, &["service", "svc", "app", "component"]) {
        return Some(val);
    }

    let mut rest = line;
    while let Some(open) = rest.find('[') {
        let after = &rest[open + 1..];
        let Some(close) = after.find(']') else {
            break;
        };
        let candidate = after[..close].trim();
        let lower = candidate.to_ascii_lowercase();
        let is_severity = matches!(
            lower.as_str(),
            "error" | "err" | "fatal" | "warn" | "warning" | "info" | "debug" | "trace" | "crit"
        );
        if !candidate.is_empty()
            && !is_severity
            && candidate.len() <= 40
            && !candidate.contains(' ')
            && parse_timestamp_str(candidate).is_none()
        {
            return Some(candidate.to_string());
        }
        rest = &after[close + 1..];
    }

    None
}

fn extract_kv_value(line: &str, keys: &[&str]) -> Option<String> {
    let lower = line.to_ascii_lowercase();

    for key in keys {
        let needle = format!("{key}=");
        let key_lower = needle.to_ascii_lowercase();
        if let Some(pos) = lower.find(&key_lower) {
            let start = pos + key_lower.len();
            let rest = &line[start..];
            let end = rest
                .find(|ch: char| ch.is_whitespace() || matches!(ch, ',' | ';' | ']' | ')'))
                .unwrap_or(rest.len());
            let value = rest[..end].trim_matches(|ch: char| matches!(ch, '"' | '\''));
            if !value.is_empty() {
                return Some(truncate_chars(value, 128));
            }
        }
    }

    None
}

fn extract_leading_timestamp(line: &str) -> Option<Timestamp> {
    let tokens: Vec<&str> = line.split_whitespace().take(2).collect();
    if let Some(first) = tokens.first() {
        let cleaned = first.trim_matches(|ch: char| matches!(ch, '[' | ']'));
        if let Some(ts) = parse_timestamp_str(cleaned) {
            return Some(ts);
        }
        if let Some(second) = tokens.get(1) {
            let combined = format!("{cleaned}T{}Z", second.trim_matches(|ch: char| matches!(ch, '[' | ']')));
            if let Some(ts) = parse_timestamp_str(&combined) {
                return Some(ts);
            }
        }
    }

    None
}

fn parse_timestamp_str(raw: &str) -> Option<Timestamp> {
    if raw.len() < 10 {
        return None;
    }

    if let Ok(ts) = raw.parse::<Timestamp>() {
        return Some(ts);
    }

    let bytes = raw.as_bytes();
    if bytes.len() >= 19
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && (bytes[10] == b' ' || bytes[10] == b'T')
    {
        let normalized = format!("{}Z", raw[..19].replace(' ', "T"));
        if let Ok(ts) = normalized.parse::<Timestamp>() {
            return Some(ts);
        }
    }

    None
}

fn strip_leading_metadata(line: &str) -> &str {
    let mut rest = line.trim();

    if let Some(first_ws) = rest.find(char::is_whitespace) {
        let head = rest[..first_ws].trim_matches(|ch: char| matches!(ch, '[' | ']'));
        if parse_timestamp_str(head).is_some() {
            rest = rest[first_ws..].trim_start();
        }
    }

    if rest.len() >= 8
        && rest.as_bytes()[2] == b':'
        && rest.as_bytes()[5] == b':'
        && let Some(ws) = rest.find(char::is_whitespace)
    {
        rest = rest[ws..].trim_start();
    }

    rest
}

fn is_uuid(token: &str) -> bool {
    let bytes = token.as_bytes();
    bytes.len() == 36
        && bytes[8] == b'-'
        && bytes[13] == b'-'
        && bytes[18] == b'-'
        && bytes[23] == b'-'
        && bytes
            .iter()
            .all(|b| b.is_ascii_hexdigit() || *b == b'-')
}

fn is_ipv4(token: &str) -> bool {
    let host = token.split(':').next().unwrap_or(token);
    let mut parts = host.split('.');
    let mut count = 0;

    for part in parts.by_ref() {
        if part.parse::<u8>().is_err() {
            return false;
        }
        count += 1;
    }

    count == 4
}

fn is_hex_id(token: &str) -> bool {
    token.len() >= 8 && token.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_number_or_duration(token: &str) -> bool {
    let stripped = token
        .trim_end_matches("ms")
        .trim_end_matches('s')
        .trim_end_matches('%');
    !stripped.is_empty() && stripped.bytes().all(|b| b.is_ascii_digit() || b == b'.')
}

fn is_variable_value(val: &str) -> bool {
    let clean = val.trim_matches(|ch: char| matches!(ch, '"' | '\''));
    is_uuid(clean) || is_ipv4(clean) || is_hex_id(clean) || is_number_or_duration(clean)
}

pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    let mut chars = text.chars();
    let collected: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{collected}…")
    } else {
        collected
    }
}
