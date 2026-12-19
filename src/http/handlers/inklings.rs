use std::collections::{BTreeMap, HashSet};

use laravel::config::Section;
use laravel::inertia::{self, Page, props};
use laravel::model::create;
use laravel::prelude::*;
use serde::Serialize;

use crate::config::services::Ollama;
use crate::jobs::OrganizeInkling;
use crate::models::{ActionItem, Inkling, InklingKind, InklingPolicy, InklingStatus, User};

#[laravel::input]
#[validate(authenticated)]
pub struct StoreInkling {
    #[validate(required, max_length(16000))]
    pub raw_content: String,
}

#[laravel::query]
pub struct VaultFilters {
    pub kind: Option<InklingKind>,
    pub tag: Option<String>,
    pub q: Option<String>,
}

#[derive(Serialize)]
struct RelatedInkling {
    id: u64,
    title: String,
    kind: Option<InklingKind>,
    shared_labels: Vec<String>,
}

#[derive(Serialize)]
struct InklingCard {
    id: u64,
    raw_content: String,
    status: InklingStatus,
    title: Option<String>,
    summary: Option<String>,
    kind: Option<InklingKind>,
    tags: Vec<String>,
    entities: Vec<String>,
    error_message: Option<String>,
    organized_at: Option<laravel::time::Timestamp>,
    created_at: laravel::time::Timestamp,
    action_items: Vec<ActionItem>,
    related: Vec<RelatedInkling>,
}

#[derive(Serialize)]
struct OpenActionItem {
    id: u64,
    inkling_id: u64,
    inkling_title: String,
    title: String,
    due_hint: Option<String>,
    completed: bool,
}

#[derive(Serialize)]
struct TagCount {
    tag: String,
    count: usize,
}

pub async fn index(
    Authenticated(user): Authenticated<User>,
    ollama: Section<Ollama>,
    Query(filters): Query<VaultFilters>,
) -> laravel::Result<Page> {
    let all_inklings = Inkling::query()
        .filter(Inkling::user_id.eq(user.id))
        .with(Inkling::action_items)
        .order_by(Inkling::created_at.desc())
        .order_by(Inkling::id.desc())
        .get()
        .await?;

    let tag_counts = build_tag_counts(&all_inklings);
    let open_action_items = build_open_action_items(&all_inklings);
    let processing_count = all_inklings
        .iter()
        .filter(|inkling| {
            matches!(
                inkling.status,
                InklingStatus::Pending | InklingStatus::Processing
            )
        })
        .count();

    let search = filters
        .q
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_lowercase);
    let active_tag = filters
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_lowercase);

    let cards: Vec<InklingCard> = all_inklings
        .iter()
        .filter(|inkling| matches_filters(inkling, filters.kind, active_tag.as_deref(), search.as_deref()))
        .map(|inkling| {
            let mut action_items: Vec<ActionItem> = inkling.action_items.to_vec();
            action_items.sort_by_key(|item| (item.completed, item.id));

            InklingCard {
                id: inkling.id,
                raw_content: inkling.raw_content.clone(),
                status: inkling.status,
                title: inkling.title.clone(),
                summary: inkling.summary.clone(),
                kind: inkling.kind,
                tags: inkling.tags.0.clone(),
                entities: inkling.entities.0.clone(),
                error_message: inkling.error_message.clone(),
                organized_at: inkling.organized_at,
                created_at: inkling.created_at,
                action_items,
                related: find_related(inkling, &all_inklings),
            }
        })
        .collect();

    let total_count = all_inklings.len();

    Ok(inertia::render(
        "Vault",
        props! {
            model => ollama.model.clone(),
            inklings => cards,
            openActionItems => open_action_items,
            tagCounts => tag_counts,
            processingCount => processing_count,
            totalCount => total_count,
            filters => serde_json::json!({
                "kind": filters.kind,
                "tag": active_tag,
                "q": search,
            }),
        },
    ))
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(input): Valid<StoreInkling>,
) -> laravel::Result<Redirect> {
    let inkling = create!(Inkling {
        user_id: user.id,
        raw_content: input.raw_content,
    })
    .await?;

    OrganizeInkling {
        inkling_id: inkling.id,
    }
    .dispatch()
    .await?;

    Ok(redirect!(index))
}

pub async fn destroy(
    Authenticated(user): Authenticated<User>,
    inkling: Inkling,
) -> laravel::Result<Redirect> {
    user.authorize(InklingPolicy::delete, &inkling).await?;

    inkling.delete().await?;

    Ok(redirect!(index))
}

fn matches_filters(
    inkling: &Inkling,
    kind: Option<InklingKind>,
    tag: Option<&str>,
    query: Option<&str>,
) -> bool {
    if let Some(expected) = kind
        && inkling.kind != Some(expected)
    {
        return false;
    }

    if let Some(expected_tag) = tag
        && !inkling
            .tags
            .0
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(expected_tag))
    {
        return false;
    }

    if let Some(needle) = query {
        let in_raw = inkling.raw_content.to_lowercase().contains(needle);
        let in_title = inkling
            .title
            .as_deref()
            .is_some_and(|title| title.to_lowercase().contains(needle));
        let in_summary = inkling
            .summary
            .as_deref()
            .is_some_and(|summary| summary.to_lowercase().contains(needle));
        let in_tags = inkling
            .tags
            .0
            .iter()
            .any(|tag| tag.to_lowercase().contains(needle));
        let in_entities = inkling
            .entities
            .0
            .iter()
            .any(|entity| entity.to_lowercase().contains(needle));

        if !(in_raw || in_title || in_summary || in_tags || in_entities) {
            return false;
        }
    }

    true
}

fn build_tag_counts(inklings: &[Inkling]) -> Vec<TagCount> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();

    for inkling in inklings {
        for tag in &inkling.tags.0 {
            *counts.entry(tag.to_lowercase()).or_insert(0) += 1;
        }
    }

    let mut result: Vec<TagCount> = counts
        .into_iter()
        .map(|(tag, count)| TagCount { tag, count })
        .collect();
    result.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.tag.cmp(&b.tag)));
    result
}

fn build_open_action_items(inklings: &[Inkling]) -> Vec<OpenActionItem> {
    let mut items = Vec::new();

    for inkling in inklings {
        let inkling_title = inkling
            .title
            .clone()
            .unwrap_or_else(|| "Untitled inkling".to_string());

        for item in inkling.action_items.iter() {
            if !item.completed {
                items.push(OpenActionItem {
                    id: item.id,
                    inkling_id: inkling.id,
                    inkling_title: inkling_title.clone(),
                    title: item.title.clone(),
                    due_hint: item.due_hint.clone(),
                    completed: item.completed,
                });
            }
        }
    }

    items
}

fn find_related(target: &Inkling, all_inklings: &[Inkling]) -> Vec<RelatedInkling> {
    let target_labels: HashSet<String> = target
        .tags
        .0
        .iter()
        .chain(target.entities.0.iter())
        .map(|label| label.to_lowercase())
        .collect();

    if target_labels.is_empty() {
        return Vec::new();
    }

    let mut matches: Vec<(usize, RelatedInkling)> = all_inklings
        .iter()
        .filter(|candidate| candidate.id != target.id && candidate.status == InklingStatus::Ready)
        .filter_map(|candidate| {
            let mut shared: Vec<String> = candidate
                .tags
                .0
                .iter()
                .chain(candidate.entities.0.iter())
                .filter(|label| target_labels.contains(&label.to_lowercase()))
                .cloned()
                .collect();
            shared.sort();
            shared.dedup_by(|a, b| a.eq_ignore_ascii_case(b));

            if shared.is_empty() {
                return None;
            }

            let score = shared.len();
            Some((
                score,
                RelatedInkling {
                    id: candidate.id,
                    title: candidate
                        .title
                        .clone()
                        .unwrap_or_else(|| "Untitled inkling".to_string()),
                    kind: candidate.kind,
                    shared_labels: shared.into_iter().take(3).collect(),
                },
            ))
        })
        .collect();

    matches.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.id.cmp(&a.1.id)));
    matches
        .into_iter()
        .take(3)
        .map(|(_, related)| related)
        .collect()
}
