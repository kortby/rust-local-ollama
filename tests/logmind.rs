use app::jobs::{IngestLogFile, RunLogInvestigation};
use app::models::{
    ConfidenceLevel, ErrorGroup, InvestigationStatus, LogEntry, LogInvestigation, LogSeverity,
    LogSource, LogSourceStatus, User,
};
use app::services::{log_parser, log_redactor};
use laravel::http::Method;
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::storage;
use laravel::testing::prelude::*;
use serde_json::json;

#[test]
fn redactor_strips_passwords_keys_tokens_and_url_credentials() {
    let sample = concat!(
        "GET /login Authorization: Bearer supersecret.jwt.token ",
        "password=myPass123 api_key=\"sk_live_abc\" ",
        "{\"token\": \"tok_999\"} ",
        "db=postgres://admin:s3cr3t@127.0.0.1:5432/app ",
        "aws=AKIAIOSFODNN7EXAMPLE ",
        "jwt=eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U"
    );

    let redacted = log_redactor::redact(sample);

    for secret in [
        "supersecret.jwt.token",
        "myPass123",
        "sk_live_abc",
        "tok_999",
        "admin:s3cr3t",
        "AKIAIOSFODNN7EXAMPLE",
        "dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U",
    ] {
        assert!(!redacted.contains(secret), "secret leaked: {secret}\nin: {redacted}");
    }
    assert!(redacted.contains("[REDACTED]"));
}

#[test]
fn parser_handles_json_plain_text_malformed_and_normalization() {
    let json_line = r#"{"timestamp":"2026-12-20T10:00:01Z","level":"ERROR","service":"api","message":"Timeout after 3001ms connecting to 10.0.0.5","trace_id":"abc-1"}"#;
    let parsed_json = log_parser::parse_line(json_line);
    assert!(!parsed_json.is_malformed);
    assert_eq!(parsed_json.severity, LogSeverity::Error);
    assert_eq!(parsed_json.service.as_deref(), Some("api"));
    assert_eq!(parsed_json.trace_id.as_deref(), Some("abc-1"));

    let text_line = "2026-12-20 10:00:02 ERROR [postgres] query failed for user 550e8400-e29b-41d4-a716-446655440000 trace_id=abc-1";
    let parsed_text = log_parser::parse_line(text_line);
    assert!(!parsed_text.is_malformed);
    assert_eq!(parsed_text.severity, LogSeverity::Error);
    assert_eq!(parsed_text.service.as_deref(), Some("postgres"));
    assert_eq!(parsed_text.trace_id.as_deref(), Some("abc-1"));

    let broken_json = r#"{"timestamp":"2026-12-20T10:00:03Z","level":"ERROR","msg":"truncated"#;
    let parsed_broken = log_parser::parse_line(broken_json);
    assert!(parsed_broken.is_malformed);

    let sig_a = log_parser::normalize_signature("Timeout after 3001ms connecting to 10.0.0.5");
    let sig_b = log_parser::normalize_signature("Timeout after 4520ms connecting to 10.0.0.9");
    assert_eq!(sig_a, sig_b);
    assert_eq!(
        log_parser::fingerprint(LogSeverity::Error, Some("api"), &sig_a),
        log_parser::fingerprint(LogSeverity::Error, Some("api"), &sig_b)
    );
}

#[laravel::test]
async fn guests_cannot_access_logmind(app: Application) {
    app.get("/logmind").await.assert_redirect_to("/login");
    app.get("/logmind/ollama/status")
        .header("accept", "application/json")
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn settings_rejects_cloud_urls_and_checks_local_ollama(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.patch("/logmind/settings")
        .acting_as(&user)
        .json(json!({
            "ollama_url": "https://api.openai.com/v1",
            "ollama_model": "gpt-4",
        }))
        .await
        .assert_invalid(&["ollama_url"]);

    app.patch("/logmind/settings")
        .acting_as(&user)
        .json(json!({
            "ollama_url": "http://127.0.0.1:11434",
            "ollama_model": "inkling-2-mini",
        }))
        .await
        .assert_redirect_to("/logmind?tab=settings");

    let _http = client::fake().with(
        "http://127.0.0.1:11434/api/tags",
        json!({
            "models": [
                { "name": "inkling-2-mini" },
                { "name": "llama3.2:3b" }
            ]
        }),
    );

    app.get("/logmind/ollama/status")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_json(json!({
            "connected": true,
            "url": "http://127.0.0.1:11434",
            "models": ["inkling-2-mini", "llama3.2:3b"],
            "error": null,
        }));

    Ok(())
}

#[laravel::test]
async fn ingest_job_streams_groups_detects_spikes_and_correlates_logs(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let _disk = storage::fake("local")?;

    let log_body = [
        r#"{"timestamp":"2026-12-20T10:00:01Z","level":"INFO","service":"api","message":"Server started"}"#,
        r#"{"timestamp":"2026-12-20T10:00:10Z","level":"ERROR","service":"api","message":"DB timeout after 3000ms","trace_id":"t-100"}"#,
        r#"{"timestamp":"2026-12-20T10:01:05Z","level":"ERROR","service":"api","message":"DB timeout after 3050ms","trace_id":"t-101"}"#,
        r#"{"timestamp":"2026-12-20T10:01:15Z","level":"ERROR","service":"api","message":"DB timeout after 3100ms","trace_id":"t-102"}"#,
        r#"{"timestamp":"2026-12-20T10:01:25Z","level":"ERROR","service":"api","message":"DB timeout after 3200ms","trace_id":"t-103"}"#,
        r#"{"timestamp":"2026-12-20T10:01:35Z","level":"ERROR","service":"api","message":"DB timeout after 3300ms","trace_id":"t-104"}"#,
        "2026-12-20 10:01:16 ERROR [postgres] connection pool exhausted trace_id=t-101",
        r#"{"timestamp":"2026-12-20T10:02:00Z","level":"ERROR","msg":"broken json"#,
    ]
    .join("\n");

    storage::put("logmind/test-incident.log", log_body.as_bytes()).await?;

    let source = create!(LogSource {
        user_id: user.id,
        display_name: "test-incident.log".to_string(),
        stored_path: "logmind/test-incident.log".to_string(),
        byte_size: log_body.len() as i64,
        status: LogSourceStatus::Queued,
    })
    .await?;

    app.job(IngestLogFile {
        log_source_id: source.id,
    })
    .await
    .assert_succeeded();

    let updated = LogSource::find_or_fail(source.id).await?;
    assert_eq!(updated.status, LogSourceStatus::Ready);
    assert_eq!(updated.total_lines, 8);
    assert_eq!(updated.error_count, 7);
    assert_eq!(updated.info_count, 1);
    assert_eq!(updated.malformed_count, 1);

    let groups = ErrorGroup::query()
        .filter(ErrorGroup::log_source_id.eq(source.id))
        .order_by(ErrorGroup::occurrence_count.desc())
        .get()
        .await?;
    assert_eq!(groups.len(), 3);

    let api_timeout = &groups[0];
    assert_eq!(api_timeout.service.as_deref(), Some("api"));
    assert_eq!(api_timeout.occurrence_count, 5);
    assert!(!api_timeout.correlations.0.is_empty());
    assert!(
        api_timeout
            .correlations
            .0
            .iter()
            .any(|link| link.basis == "shared_identifier")
    );

    Ok(())
}

#[laravel::test]
async fn investigation_job_redacts_secrets_and_filters_hallucinated_ids(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let source = create!(LogSource {
        user_id: user.id,
        display_name: "api.log".to_string(),
        stored_path: "logmind/missing.log".to_string(),
        status: LogSourceStatus::Ready,
    })
    .await?;

    let group = create!(ErrorGroup {
        user_id: user.id,
        log_source_id: source.id,
        fingerprint: "fp-test-1".to_string(),
        signature: "auth failed password=<val>".to_string(),
        sample_message: "auth failed password=supersecret".to_string(),
        severity: LogSeverity::Error,
        service: Some("api".to_string()),
        occurrence_count: 2,
    })
    .await?;

    let real_entry = create!(LogEntry {
        user_id: user.id,
        log_source_id: source.id,
        error_group_id: Some(group.id),
        line_number: 1,
        severity: LogSeverity::Error,
        service: Some("api".to_string()),
        message: "auth failed password=supersecret token=tok_secret123".to_string(),
        raw_line: "auth failed password=supersecret token=tok_secret123".to_string(),
    })
    .await?;

    let investigation = create!(LogInvestigation {
        user_id: user.id,
        error_group_id: group.id,
        fingerprint: group.fingerprint.clone(),
        model: "inkling-2-mini".to_string(),
        status: InvestigationStatus::Pending,
        occurrence_count_at_run: 2,
    })
    .await?;

    let ai_payload = json!({
        "summary": "Authentication failures occurred in the api service.",
        "symptoms": ["Repeated auth failed errors"],
        "root_causes": ["Possible rotated or invalid credential"],
        "confidence": "medium",
        "confidence_reason": "Single error message without upstream identity logs.",
        "supporting_entry_ids": [real_entry.id, 99999999],
        "next_steps": ["Check identity provider logs"],
        "possible_solutions": ["Rotate credentials and verify secret sync"]
    });

    let http = client::fake().with(
        "http://127.0.0.1:11434/api/chat",
        json!({
            "message": {
                "role": "assistant",
                "content": ai_payload.to_string(),
            }
        }),
    );

    app.job(RunLogInvestigation {
        investigation_id: investigation.id,
    })
    .await
    .assert_succeeded();

    http.assert_sent(|request| {
        let body = request.data().to_string();
        request.method() == Method::POST
            && body.contains("<untrusted_logs>")
            && body.contains("[REDACTED]")
            && !body.contains("supersecret")
            && !body.contains("tok_secret123")
    });

    let updated = LogInvestigation::find_or_fail(investigation.id).await?;
    assert_eq!(updated.status, InvestigationStatus::Ready);
    assert_eq!(updated.confidence, Some(ConfidenceLevel::Medium));
    assert_eq!(updated.supporting_entry_ids.0, vec![real_entry.id]);

    Ok(())
}

#[laravel::test]
async fn users_cannot_delete_or_investigate_another_users_logmind_records(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let queue = queue::fake();

    let source = create!(LogSource {
        user_id: owner.id,
        display_name: "owner.log".to_string(),
        stored_path: "logmind/owner.log".to_string(),
        status: LogSourceStatus::Ready,
    })
    .await?;

    let group = create!(ErrorGroup {
        user_id: owner.id,
        log_source_id: source.id,
        fingerprint: "fp-owner".to_string(),
        signature: "boom".to_string(),
        sample_message: "boom".to_string(),
        severity: LogSeverity::Error,
        occurrence_count: 1,
    })
    .await?;

    app.post(format!("/logmind/groups/{}/investigations", group.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    app.delete(format!("/logmind/sources/{}", source.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    queue.assert_nothing_pushed();

    app.post(format!("/logmind/groups/{}/investigations", group.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/logmind?tab=investigations");

    queue.assert_pushed_where::<RunLogInvestigation>(|_| true);

    app.get("/logmind")
        .acting_as(&owner)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LogMind")
        .has_count("sources", 1)
        .has_count("groups", 1)
        .has_count("investigations", 1);

    app.get("/logmind")
        .acting_as(&stranger)
        .await
        .assert_ok()
        .assert_inertia()
        .component("LogMind")
        .has_count("sources", 0)
        .has_count("groups", 0)
        .has_count("investigations", 0);

    Ok(())
}
