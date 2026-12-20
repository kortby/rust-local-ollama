use app::models::User;
use laravel::http::Method;
use laravel::http::client;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn guests_cannot_access_the_studio(app: Application) {
    app.get("/studio").await.assert_redirect_to("/login");

    app.post("/studio/rewrites")
        .json(json!({ "text": "Hello world", "mode": "tighten" }))
        .await
        .assert_unauthorized();

    app.post("/studio/critiques")
        .json(json!({ "text": "Hello world" }))
        .await
        .assert_unauthorized();
}

#[laravel::test]
async fn studio_renders_with_the_configured_model(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    app.get("/studio")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Studio")
        .equals("model", "inkling-2-mini");

    Ok(())
}

#[laravel::test]
async fn rewrite_validates_input_and_custom_instruction(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake();

    app.post("/studio/rewrites")
        .acting_as(&user)
        .json(json!({ "text": "   ", "mode": "tighten" }))
        .await
        .assert_invalid(&["text"]);

    app.post("/studio/rewrites")
        .acting_as(&user)
        .json(json!({ "text": "Draft text", "mode": "custom", "instruction": "   " }))
        .await
        .assert_invalid(&["instruction"]);

    http.assert_nothing_sent();

    Ok(())
}

#[laravel::test]
async fn rewrite_calls_ollama_and_strips_wrapping_quotes(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().with(
        "http://127.0.0.1:11434/api/chat",
        json!({
            "message": {
                "role": "assistant",
                "content": "\"Switch search to Postgres FTS before beta. I will benchmark by Friday.\"",
            }
        }),
    );

    app.post("/studio/rewrites")
        .acting_as(&user)
        .json(json!({
            "text": "I was thinking we should maybe switch search to Postgres FTS before beta.",
            "mode": "direct",
        }))
        .await
        .assert_ok()
        .assert_json(json!({
            "rewritten": "Switch search to Postgres FTS before beta. I will benchmark by Friday.",
            "mode": "direct",
            "model": "inkling-2-mini",
        }));

    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == "http://127.0.0.1:11434/api/chat"
            && request.data()["model"] == "inkling-2-mini"
            && request.data()["stream"] == false
    });

    Ok(())
}

#[laravel::test]
async fn critique_returns_structured_suggestions_from_ollama(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let structured = json!({
        "readability": "Moderate",
        "tone": "Hedging",
        "suggestions": [
            {
                "category": "conciseness",
                "issue": "Cut filler words to state the point faster.",
                "original": "just wanted to quickly reach out",
                "suggested": "following up"
            },
            {
                "category": "clarity",
                "issue": "No-op suggestion should be filtered.",
                "original": "same phrase",
                "suggested": "same phrase"
            }
        ]
    });

    let http = client::fake().with(
        "http://127.0.0.1:11434/api/chat",
        json!({
            "message": {
                "role": "assistant",
                "content": structured.to_string(),
            }
        }),
    );

    app.post("/studio/critiques")
        .acting_as(&user)
        .json(json!({
            "text": "I just wanted to quickly reach out about search latency.",
        }))
        .await
        .assert_ok()
        .assert_json(json!({
            "model": "inkling-2-mini",
            "critique": {
                "readability": "Moderate",
                "tone": "Hedging",
                "suggestions": [
                    {
                        "category": "conciseness",
                        "issue": "Cut filler words to state the point faster.",
                        "original": "just wanted to quickly reach out",
                        "suggested": "following up"
                    }
                ]
            }
        }));

    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == "http://127.0.0.1:11434/api/chat"
            && request.data()["model"] == "inkling-2-mini"
            && request.data()["format"]["type"] == "object"
    });

    Ok(())
}

#[laravel::test]
async fn studio_returns_bad_gateway_when_ollama_is_unreachable(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let http = client::fake().with(
        "http://127.0.0.1:11434/api/chat",
        client::failed_connection(),
    );

    app.post("/studio/rewrites")
        .acting_as(&user)
        .json(json!({ "text": "Draft", "mode": "tighten" }))
        .await
        .assert_status(502)
        .assert_see("Could not reach Ollama");

    app.post("/studio/critiques")
        .acting_as(&user)
        .json(json!({ "text": "Draft" }))
        .await
        .assert_status(502)
        .assert_see("Could not reach Ollama");

    http.assert_sent_count(2);

    Ok(())
}
