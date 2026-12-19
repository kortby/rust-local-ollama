use app::jobs::OrganizeInkling;
use app::models::{ActionItem, Inkling, InklingKind, InklingStatus, User};
use laravel::http::Method;
use laravel::http::client;
use laravel::model::create;
use laravel::queue;
use laravel::testing::prelude::*;
use serde_json::json;

#[laravel::test]
async fn guests_are_redirected_from_the_vault(app: Application) {
    app.get("/vault").await.assert_redirect_to("/login");
    app.post("/vault")
        .form([("raw_content", "A rough thought")])
        .await
        .assert_redirect_to("/login");
}

#[laravel::test]
async fn capturing_an_inkling_saves_it_and_dispatches_the_organize_job(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let queue = queue::fake();

    app.post("/vault")
        .acting_as(&user)
        .form([("raw_content", "Build a local-first search prototype by Friday")])
        .await
        .assert_redirect_to("/vault");

    let inkling = Inkling::query()
        .filter(Inkling::user_id.eq(user.id))
        .first_or_fail()
        .await?;

    assert_eq!(inkling.status, InklingStatus::Pending);
    assert_eq!(
        inkling.raw_content,
        "Build a local-first search prototype by Friday"
    );

    queue.assert_pushed_where::<OrganizeInkling>(|job| job.inkling_id == inkling.id);

    Ok(())
}

#[laravel::test]
async fn capturing_an_inkling_requires_content(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let queue = queue::fake();

    app.post("/vault")
        .acting_as(&user)
        .form([("raw_content", "   ")])
        .await
        .assert_invalid(&["raw_content"]);

    queue.assert_nothing_pushed();

    Ok(())
}

#[laravel::test]
async fn organize_inkling_job_persists_structured_output_and_action_items(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let inkling = create!(Inkling::factory() {
        user_id: user.id,
        raw_content: "Talked with Maya about switching search to Postgres FTS. Benchmark latency by Friday.",
    })
    .await?;

    let structured = json!({
        "title": "Switch search to Postgres FTS",
        "summary": "Discussed migrating search to Postgres full-text search with Maya and benchmarking latency.",
        "kind": "decision",
        "tags": ["Postgres", "Search", "postgres", "  "],
        "entities": ["Maya", "Postgres", "maya"],
        "action_items": [
            { "title": "Benchmark Postgres FTS latency", "due_hint": "Friday" },
            { "title": "   ", "due_hint": null }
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

    app.job(OrganizeInkling {
        inkling_id: inkling.id,
    })
    .await
    .assert_succeeded();

    http.assert_sent(|request| {
        request.method() == Method::POST
            && request.url() == "http://127.0.0.1:11434/api/chat"
            && request.data()["model"] == "inkling-2-mini"
            && request.data()["stream"] == false
            && request.data()["format"]["type"] == "object"
    });

    let updated = Inkling::find_or_fail(inkling.id).await?;
    assert_eq!(updated.status, InklingStatus::Ready);
    assert_eq!(
        updated.title.as_deref(),
        Some("Switch search to Postgres FTS")
    );
    assert_eq!(updated.kind, Some(InklingKind::Decision));
    assert_eq!(updated.tags.0, vec!["postgres", "search"]);
    assert_eq!(updated.entities.0, vec!["Maya", "Postgres"]);
    assert!(updated.organized_at.is_some());

    let items = ActionItem::query()
        .filter(ActionItem::inkling_id.eq(inkling.id))
        .get()
        .await?;
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].title, "Benchmark Postgres FTS latency");
    assert_eq!(items[0].due_hint.as_deref(), Some("Friday"));
    assert!(!items[0].completed);

    Ok(())
}

#[laravel::test]
async fn organize_inkling_job_marks_inkling_failed_when_ollama_is_down(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let inkling = create!(Inkling::factory() {
        user_id: user.id,
        raw_content: "Quick thought",
    })
    .await?;

    let _http = client::fake().with(
        "http://127.0.0.1:11434/api/chat",
        client::failed_connection(),
    );

    app.job(OrganizeInkling {
        inkling_id: inkling.id,
    })
    .await
    .assert_failed();

    let updated = Inkling::find_or_fail(inkling.id).await?;
    assert_eq!(updated.status, InklingStatus::Failed);
    assert!(
        updated
            .error_message
            .as_deref()
            .is_some_and(|message| message.contains("Could not reach Ollama"))
    );

    Ok(())
}

#[laravel::test]
async fn vault_renders_related_notes_and_filters_by_kind_tag_and_query(
    app: Application,
) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let other_user = User::factory().create().await?;

    let first = create!(Inkling::factory().ready() {
        user_id: user.id,
        title: Some("Postgres search benchmark".to_string()),
        kind: Some(InklingKind::Decision),
        tags: vec!["postgres".to_string(), "search".to_string()],
    })
    .await?;

    let second = create!(Inkling::factory().ready() {
        user_id: user.id,
        title: Some("Index tuning idea".to_string()),
        kind: Some(InklingKind::Idea),
        tags: vec!["postgres".to_string()],
    })
    .await?;

    create!(Inkling::factory().ready() {
        user_id: other_user.id,
        title: Some("Private note".to_string()),
        tags: vec!["postgres".to_string()],
    })
    .await?;

    app.get("/vault")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .component("Vault")
        .equals("model", "inkling-2-mini")
        .has_count("inklings", 2)
        .first("inklings", |card| {
            card.equals("id", second.id)
                .first("related", |link| link.equals("id", first.id).etc())
                .etc()
        });

    app.get("/vault?kind=decision")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("inklings", 1)
        .equals("inklings.0.id", first.id);

    app.get("/vault?tag=search")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("inklings", 1)
        .equals("inklings.0.id", first.id);

    app.get("/vault?q=tuning")
        .acting_as(&user)
        .await
        .assert_ok()
        .assert_inertia()
        .has_count("inklings", 1)
        .equals("inklings.0.id", second.id);

    Ok(())
}

#[laravel::test]
async fn users_can_toggle_and_delete_their_action_items_and_cannot_touch_others(
    app: Application,
) -> laravel::Result<()> {
    let owner = User::factory().create().await?;
    let stranger = User::factory().create().await?;
    let queue = queue::fake();

    let inkling = create!(Inkling::factory().ready() {
        user_id: owner.id,
    })
    .await?;

    let item = create!(ActionItem::factory() {
        user_id: owner.id,
        inkling_id: inkling.id,
        title: "Ship vault".to_string(),
    })
    .await?;

    app.patch(format!("/action-items/{}", item.id))
        .acting_as(&stranger)
        .json(json!({ "completed": true }))
        .await
        .assert_forbidden();

    app.delete(format!("/action-items/{}", item.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    app.post(format!("/vault/{}/organize", inkling.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    app.delete(format!("/vault/{}", inkling.id))
        .acting_as(&stranger)
        .await
        .assert_forbidden();

    app.patch(format!("/action-items/{}", item.id))
        .acting_as(&owner)
        .json(json!({ "completed": true }))
        .await
        .assert_redirect();

    let updated = ActionItem::find_or_fail(item.id).await?;
    assert!(updated.completed);
    assert!(updated.completed_at.is_some());

    app.post(format!("/vault/{}/organize", inkling.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/vault");

    queue.assert_pushed_where::<OrganizeInkling>(|job| job.inkling_id == inkling.id);

    app.delete(format!("/action-items/{}", item.id))
        .acting_as(&owner)
        .await
        .assert_redirect();

    app.assert_model_missing(&item).await;

    app.delete(format!("/vault/{}", inkling.id))
        .acting_as(&owner)
        .await
        .assert_redirect_to("/vault");

    app.assert_model_missing(&inkling).await;

    Ok(())
}
