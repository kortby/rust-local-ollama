import InputError from '@/components/InputError';
import PrimaryButton from '@/components/PrimaryButton';
import SecondaryButton from '@/components/SecondaryButton';
import AuthenticatedLayout from '@/layouts/AuthenticatedLayout';
import { Head, router, useForm, usePoll } from '@inertiajs/react';
import { FormEvent, KeyboardEvent, useEffect, useState } from 'react';

type InklingStatus = 'pending' | 'processing' | 'ready' | 'failed';
type InklingKind = 'idea' | 'task' | 'meeting' | 'reference' | 'decision' | 'journal';

interface ActionItem {
    id: number;
    inkling_id: number;
    title: string;
    due_hint: string | null;
    completed: boolean;
    completed_at: string | null;
}

interface RelatedInkling {
    id: number;
    title: string;
    kind: InklingKind | null;
    shared_labels: string[];
}

interface InklingCard {
    id: number;
    raw_content: string;
    status: InklingStatus;
    title: string | null;
    summary: string | null;
    kind: InklingKind | null;
    tags: string[];
    entities: string[];
    error_message: string | null;
    organized_at: string | null;
    created_at: string;
    action_items: ActionItem[];
    related: RelatedInkling[];
}

interface OpenActionItem {
    id: number;
    inkling_id: number;
    inkling_title: string;
    title: string;
    due_hint: string | null;
    completed: boolean;
}

interface TagCount {
    tag: string;
    count: number;
}

interface VaultFilters {
    kind: InklingKind | null;
    tag: string | null;
    q: string | null;
}

interface VaultProps {
    model: string;
    inklings: InklingCard[];
    openActionItems: OpenActionItem[];
    tagCounts: TagCount[];
    processingCount: number;
    totalCount: number;
    filters: VaultFilters;
}

const KIND_OPTIONS: { value: InklingKind; label: string; badge: string }[] = [
    { value: 'idea', label: 'Idea', badge: 'bg-amber-100 text-amber-800' },
    { value: 'task', label: 'Task', badge: 'bg-blue-100 text-blue-800' },
    { value: 'meeting', label: 'Meeting', badge: 'bg-purple-100 text-purple-800' },
    { value: 'reference', label: 'Reference', badge: 'bg-emerald-100 text-emerald-800' },
    { value: 'decision', label: 'Decision', badge: 'bg-rose-100 text-rose-800' },
    { value: 'journal', label: 'Journal', badge: 'bg-slate-100 text-slate-700' },
];

const KIND_META = Object.fromEntries(KIND_OPTIONS.map((option) => [option.value, option])) as Record<
    InklingKind,
    { value: InklingKind; label: string; badge: string }
>;

const EXAMPLE_CAPTURE =
    'Talked with Maya about moving search from LIKE queries to Postgres full-text before the beta launch. Need to benchmark query latency by Friday and share the numbers with Ben.';

function formatRelativeDate(iso: string): string {
    const date = new Date(iso);

    if (Number.isNaN(date.getTime())) {
        return '';
    }

    return date.toLocaleString(undefined, {
        month: 'short',
        day: 'numeric',
        hour: 'numeric',
        minute: '2-digit',
    });
}

export default function Vault({
    model,
    inklings,
    openActionItems,
    tagCounts,
    processingCount,
    totalCount,
    filters,
}: VaultProps) {
    const { data, setData, post, processing, errors, reset } = useForm({
        raw_content: '',
    });

    const [searchInput, setSearchInput] = useState(filters.q ?? '');
    const [expandedIds, setExpandedIds] = useState<Record<number, boolean>>({});
    const [highlightedId, setHighlightedId] = useState<number | null>(null);

    const { start, stop } = usePoll(
        2500,
        {
            only: ['inklings', 'openActionItems', 'tagCounts', 'processingCount', 'totalCount'],
        },
        { autoStart: false },
    );

    useEffect(() => {
        if (processingCount > 0) {
            start();
        } else {
            stop();
        }
    }, [processingCount, start, stop]);

    useEffect(() => {
        setSearchInput(filters.q ?? '');
    }, [filters.q]);

    const applyFilters = (next: Partial<VaultFilters>) => {
        const merged: VaultFilters = {
            kind: next.kind !== undefined ? next.kind : filters.kind,
            tag: next.tag !== undefined ? next.tag : filters.tag,
            q: next.q !== undefined ? next.q : filters.q,
        };

        const params: Record<string, string> = {};

        if (merged.kind) {
            params.kind = merged.kind;
        }
        if (merged.tag) {
            params.tag = merged.tag;
        }
        if (merged.q?.trim()) {
            params.q = merged.q.trim();
        }

        router.get('/vault', params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const submitCapture = () => {
        if (!data.raw_content.trim() || processing) {
            return;
        }

        post('/vault', {
            preserveScroll: true,
            onSuccess: () => reset('raw_content'),
        });
    };

    const handleCaptureSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        submitCapture();
    };

    const handleCaptureKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if ((event.metaKey || event.ctrlKey) && event.key === 'Enter') {
            event.preventDefault();
            submitCapture();
        }
    };

    const handleSearchSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        applyFilters({ q: searchInput || null });
    };

    const toggleActionItem = (item: { id: number; completed: boolean }) => {
        router.patch(`/action-items/${item.id}`, { completed: !item.completed }, { preserveScroll: true });
    };

    const deleteActionItem = (id: number) => {
        router.delete(`/action-items/${id}`, { preserveScroll: true });
    };

    const reorganizeInkling = (id: number) => {
        router.post(`/vault/${id}/organize`, {}, { preserveScroll: true });
    };

    const deleteInkling = (id: number) => {
        router.delete(`/vault/${id}`, { preserveScroll: true });
    };

    const toggleOriginal = (id: number) => {
        setExpandedIds((prev) => ({ ...prev, [id]: !prev[id] }));
    };

    const jumpToInkling = (id: number) => {
        const element = document.getElementById(`inkling-${id}`);

        if (element) {
            element.scrollIntoView({ behavior: 'smooth', block: 'center' });
            setHighlightedId(id);
            window.setTimeout(() => setHighlightedId((current) => (current === id ? null : current)), 1800);
        }
    };

    const hasActiveFilters = Boolean(filters.kind || filters.tag || filters.q);

    return (
        <AuthenticatedLayout
            header={
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                        <h2 className="text-xl font-semibold leading-tight text-gray-800">Inkling Vault</h2>
                        <span className="inline-flex items-center rounded-full bg-gray-100 px-2.5 py-0.5 text-xs font-medium text-gray-700">
                            {model}
                        </span>
                    </div>

                    <div className="flex items-center gap-3 text-xs text-gray-600">
                        <span>
                            <strong className="font-semibold text-gray-900">{totalCount}</strong>{' '}
                            {totalCount === 1 ? 'note' : 'notes'}
                        </span>
                        <span>
                            <strong className="font-semibold text-gray-900">{openActionItems.length}</strong> open{' '}
                            {openActionItems.length === 1 ? 'task' : 'tasks'}
                        </span>
                        {processingCount > 0 && (
                            <span className="inline-flex items-center gap-1.5 rounded-full bg-indigo-50 px-2.5 py-0.5 font-medium text-indigo-700">
                                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-indigo-600" />
                                Organizing {processingCount}
                            </span>
                        )}
                    </div>
                </div>
            }
        >
            <Head title="Inkling Vault" />

            <div className="py-8">
                <div className="mx-auto max-w-7xl px-4 sm:px-6 lg:px-8">
                    <div className="mb-6 overflow-hidden rounded-lg bg-white shadow-sm">
                        <form onSubmit={handleCaptureSubmit} className="p-5">
                            <div className="flex items-center justify-between gap-2">
                                <label htmlFor="raw_content" className="text-sm font-medium text-gray-900">
                                    Drop a raw thought, meeting note, or snippet
                                </label>
                                {!data.raw_content && (
                                    <button
                                        type="button"
                                        onClick={() => setData('raw_content', EXAMPLE_CAPTURE)}
                                        className="text-xs font-medium text-indigo-600 hover:text-indigo-500"
                                    >
                                        Try an example
                                    </button>
                                )}
                            </div>

                            <textarea
                                id="raw_content"
                                value={data.raw_content}
                                onChange={(event) => setData('raw_content', event.target.value)}
                                onKeyDown={handleCaptureKeyDown}
                                placeholder="Dump anything messy here — your local model will title, tag, summarize, extract tasks, and link related notes in the background..."
                                rows={3}
                                disabled={processing}
                                className="mt-2 block w-full resize-y rounded-md border-gray-300 text-sm shadow-sm focus:border-indigo-500 focus:ring-indigo-500 disabled:bg-gray-50"
                            />

                            <InputError message={errors.raw_content} className="mt-2" />

                            <div className="mt-3 flex flex-wrap items-center justify-between gap-3">
                                <p className="text-xs text-gray-500">
                                    100% local via Ollama. Press Cmd/Ctrl+Enter to save &amp; organize.
                                </p>

                                <PrimaryButton type="submit" disabled={processing || !data.raw_content.trim()}>
                                    {processing ? 'Saving...' : 'Save & organize'}
                                </PrimaryButton>
                            </div>
                        </form>
                    </div>

                    <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
                        <div className="flex flex-col gap-4 lg:col-span-8">
                            <div className="flex flex-col gap-3 rounded-lg bg-white p-4 shadow-sm">
                                <form onSubmit={handleSearchSubmit} className="flex gap-2">
                                    <input
                                        type="search"
                                        value={searchInput}
                                        onChange={(event) => setSearchInput(event.target.value)}
                                        placeholder="Search titles, summaries, tags, or people..."
                                        className="block w-full rounded-md border-gray-300 text-sm shadow-sm focus:border-indigo-500 focus:ring-indigo-500"
                                    />
                                    <SecondaryButton type="submit" className="shrink-0">
                                        Search
                                    </SecondaryButton>
                                </form>

                                <div className="flex flex-wrap items-center gap-2">
                                    <button
                                        type="button"
                                        onClick={() => applyFilters({ kind: null })}
                                        className={`rounded-full px-3 py-1 text-xs font-medium transition ${
                                            !filters.kind
                                                ? 'bg-gray-800 text-white'
                                                : 'bg-gray-100 text-gray-600 hover:bg-gray-200'
                                        }`}
                                    >
                                        All
                                    </button>
                                    {KIND_OPTIONS.map((option) => (
                                        <button
                                            key={option.value}
                                            type="button"
                                            onClick={() =>
                                                applyFilters({
                                                    kind: filters.kind === option.value ? null : option.value,
                                                })
                                            }
                                            className={`rounded-full px-3 py-1 text-xs font-medium transition ${
                                                filters.kind === option.value
                                                    ? 'bg-gray-800 text-white'
                                                    : 'bg-gray-100 text-gray-600 hover:bg-gray-200'
                                            }`}
                                        >
                                            {option.label}
                                        </button>
                                    ))}

                                    {filters.tag && (
                                        <button
                                            type="button"
                                            onClick={() => applyFilters({ tag: null })}
                                            className="inline-flex items-center gap-1 rounded-full bg-indigo-100 px-3 py-1 text-xs font-medium text-indigo-800 hover:bg-indigo-200"
                                        >
                                            #{filters.tag}
                                            <span aria-hidden="true">×</span>
                                        </button>
                                    )}

                                    {hasActiveFilters && (
                                        <button
                                            type="button"
                                            onClick={() => {
                                                setSearchInput('');
                                                applyFilters({ kind: null, tag: null, q: null });
                                            }}
                                            className="ms-auto text-xs font-medium text-gray-500 hover:text-gray-700"
                                        >
                                            Clear filters
                                        </button>
                                    )}
                                </div>
                            </div>

                            {inklings.length === 0 ? (
                                <div className="rounded-lg bg-white p-10 text-center shadow-sm">
                                    <h3 className="text-base font-semibold text-gray-900">
                                        {hasActiveFilters ? 'No inklings match those filters' : 'Your vault is empty'}
                                    </h3>
                                    <p className="mt-1 text-sm text-gray-500">
                                        {hasActiveFilters
                                            ? 'Try clearing a filter or searching for another term.'
                                            : 'Capture a rough note above and let inkling-2-mini turn it into structured knowledge.'}
                                    </p>
                                </div>
                            ) : (
                                inklings.map((inkling) => {
                                    const kindMeta = inkling.kind ? KIND_META[inkling.kind] : null;
                                    const isWorking = inkling.status === 'pending' || inkling.status === 'processing';
                                    const isExpanded = Boolean(expandedIds[inkling.id]);
                                    const isHighlighted = highlightedId === inkling.id;

                                    return (
                                        <article
                                            key={inkling.id}
                                            id={`inkling-${inkling.id}`}
                                            className={`rounded-lg bg-white p-5 shadow-sm transition ${
                                                isHighlighted ? 'ring-2 ring-indigo-500' : ''
                                            }`}
                                        >
                                            <div className="flex flex-wrap items-start justify-between gap-3">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    {kindMeta && (
                                                        <button
                                                            type="button"
                                                            onClick={() => applyFilters({ kind: kindMeta.value })}
                                                            className={`rounded-full px-2.5 py-0.5 text-xs font-medium ${kindMeta.badge}`}
                                                        >
                                                            {kindMeta.label}
                                                        </button>
                                                    )}

                                                    {isWorking && (
                                                        <span className="inline-flex items-center gap-1.5 rounded-full bg-indigo-50 px-2.5 py-0.5 text-xs font-medium text-indigo-700">
                                                            <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-indigo-600" />
                                                            {inkling.status === 'pending' ? 'Queued' : 'Organizing...'}
                                                        </span>
                                                    )}

                                                    {inkling.status === 'failed' && (
                                                        <span className="inline-flex items-center rounded-full bg-red-100 px-2.5 py-0.5 text-xs font-medium text-red-700">
                                                            Failed
                                                        </span>
                                                    )}

                                                    <span className="text-xs text-gray-400">
                                                        {formatRelativeDate(inkling.created_at)}
                                                    </span>
                                                </div>

                                                <div className="flex items-center gap-2 text-xs">
                                                    {!isWorking && (
                                                        <button
                                                            type="button"
                                                            onClick={() => reorganizeInkling(inkling.id)}
                                                            className="font-medium text-gray-500 hover:text-indigo-600"
                                                        >
                                                            {inkling.status === 'failed' ? 'Retry' : 'Re-organize'}
                                                        </button>
                                                    )}
                                                    <button
                                                        type="button"
                                                        onClick={() => deleteInkling(inkling.id)}
                                                        className="font-medium text-gray-400 hover:text-red-600"
                                                    >
                                                        Delete
                                                    </button>
                                                </div>
                                            </div>

                                            <h3 className="mt-2 text-base font-semibold text-gray-900">
                                                {inkling.title ?? 'Organizing note...'}
                                            </h3>

                                            {inkling.summary ? (
                                                <p className="mt-1 text-sm leading-relaxed text-gray-700">
                                                    {inkling.summary}
                                                </p>
                                            ) : (
                                                <p className="mt-1 whitespace-pre-wrap text-sm leading-relaxed text-gray-600">
                                                    {inkling.raw_content}
                                                </p>
                                            )}

                                            {inkling.status === 'failed' && inkling.error_message && (
                                                <p className="mt-2 rounded-md bg-red-50 px-3 py-2 text-xs text-red-700">
                                                    {inkling.error_message}
                                                </p>
                                            )}

                                            {(inkling.tags.length > 0 || inkling.entities.length > 0) && (
                                                <div className="mt-3 flex flex-wrap items-center gap-1.5">
                                                    {inkling.tags.map((tag) => (
                                                        <button
                                                            key={tag}
                                                            type="button"
                                                            onClick={() => applyFilters({ tag })}
                                                            className="rounded-md bg-gray-100 px-2 py-0.5 text-xs font-medium text-gray-700 hover:bg-indigo-50 hover:text-indigo-700"
                                                        >
                                                            #{tag}
                                                        </button>
                                                    ))}
                                                    {inkling.entities.map((entity) => (
                                                        <span
                                                            key={entity}
                                                            className="rounded-md border border-gray-200 px-2 py-0.5 text-xs text-gray-500"
                                                        >
                                                            {entity}
                                                        </span>
                                                    ))}
                                                </div>
                                            )}

                                            {inkling.action_items.length > 0 && (
                                                <ul className="mt-4 space-y-2 border-t border-gray-100 pt-3">
                                                    {inkling.action_items.map((item) => (
                                                        <li
                                                            key={item.id}
                                                            className="flex items-start justify-between gap-2 text-sm"
                                                        >
                                                            <label className="flex cursor-pointer items-start gap-2">
                                                                <input
                                                                    type="checkbox"
                                                                    checked={item.completed}
                                                                    onChange={() => toggleActionItem(item)}
                                                                    className="mt-0.5 rounded border-gray-300 text-indigo-600 shadow-sm focus:ring-indigo-500"
                                                                />
                                                                <span
                                                                    className={
                                                                        item.completed
                                                                            ? 'text-gray-400 line-through'
                                                                            : 'text-gray-800'
                                                                    }
                                                                >
                                                                    {item.title}
                                                                </span>
                                                            </label>
                                                            <div className="flex shrink-0 items-center gap-2">
                                                                {item.due_hint && (
                                                                    <span className="rounded bg-amber-50 px-1.5 py-0.5 text-xs text-amber-700">
                                                                        {item.due_hint}
                                                                    </span>
                                                                )}
                                                                <button
                                                                    type="button"
                                                                    onClick={() => deleteActionItem(item.id)}
                                                                    className="text-xs text-gray-300 hover:text-red-500"
                                                                    aria-label="Delete task"
                                                                >
                                                                    ×
                                                                </button>
                                                            </div>
                                                        </li>
                                                    ))}
                                                </ul>
                                            )}

                                            {inkling.related.length > 0 && (
                                                <div className="mt-3 flex flex-wrap items-center gap-2 border-t border-gray-100 pt-3 text-xs text-gray-500">
                                                    <span className="font-medium">Connected:</span>
                                                    {inkling.related.map((link) => (
                                                        <button
                                                            key={link.id}
                                                            type="button"
                                                            onClick={() => jumpToInkling(link.id)}
                                                            className="rounded-full bg-indigo-50 px-2.5 py-0.5 font-medium text-indigo-700 hover:bg-indigo-100"
                                                        >
                                                            {link.title}
                                                        </button>
                                                    ))}
                                                </div>
                                            )}

                                            {inkling.summary && (
                                                <div className="mt-3">
                                                    <button
                                                        type="button"
                                                        onClick={() => toggleOriginal(inkling.id)}
                                                        className="text-xs font-medium text-gray-400 hover:text-gray-600"
                                                    >
                                                        {isExpanded ? 'Hide original note' : 'Show original note'}
                                                    </button>

                                                    {isExpanded && (
                                                        <p className="mt-2 whitespace-pre-wrap rounded-md bg-gray-50 p-3 text-xs leading-relaxed text-gray-600">
                                                            {inkling.raw_content}
                                                        </p>
                                                    )}
                                                </div>
                                            )}
                                        </article>
                                    );
                                })
                            )}
                        </div>

                        <aside className="flex flex-col gap-6 lg:col-span-4">
                            <section className="rounded-lg bg-white p-5 shadow-sm lg:sticky lg:top-6">
                                <h3 className="text-sm font-semibold text-gray-900">
                                    Open action items ({openActionItems.length})
                                </h3>

                                {openActionItems.length === 0 ? (
                                    <p className="mt-2 text-xs text-gray-500">
                                        Action items extracted from your notes will appear here.
                                    </p>
                                ) : (
                                    <ul className="mt-3 space-y-3">
                                        {openActionItems.map((item) => (
                                            <li key={item.id} className="flex items-start gap-2 text-sm">
                                                <input
                                                    type="checkbox"
                                                    checked={item.completed}
                                                    onChange={() => toggleActionItem(item)}
                                                    className="mt-0.5 rounded border-gray-300 text-indigo-600 shadow-sm focus:ring-indigo-500"
                                                />
                                                <div className="min-w-0 flex-1">
                                                    <p className="text-gray-800">{item.title}</p>
                                                    <div className="mt-0.5 flex flex-wrap items-center gap-2 text-xs text-gray-500">
                                                        {item.due_hint && (
                                                            <span className="font-medium text-amber-700">
                                                                {item.due_hint}
                                                            </span>
                                                        )}
                                                        <button
                                                            type="button"
                                                            onClick={() => jumpToInkling(item.inkling_id)}
                                                            className="truncate text-indigo-600 hover:underline"
                                                        >
                                                            {item.inkling_title}
                                                        </button>
                                                    </div>
                                                </div>
                                            </li>
                                        ))}
                                    </ul>
                                )}

                                {tagCounts.length > 0 && (
                                    <div className="mt-6 border-t border-gray-100 pt-5">
                                        <h3 className="text-sm font-semibold text-gray-900">Topics</h3>
                                        <div className="mt-3 flex flex-wrap gap-2">
                                            {tagCounts.map(({ tag, count }) => (
                                                <button
                                                    key={tag}
                                                    type="button"
                                                    onClick={() =>
                                                        applyFilters({ tag: filters.tag === tag ? null : tag })
                                                    }
                                                    className={`inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium transition ${
                                                        filters.tag === tag
                                                            ? 'bg-indigo-600 text-white'
                                                            : 'bg-gray-100 text-gray-700 hover:bg-gray-200'
                                                    }`}
                                                >
                                                    <span>#{tag}</span>
                                                    <span
                                                        className={
                                                            filters.tag === tag ? 'text-indigo-200' : 'text-gray-400'
                                                        }
                                                    >
                                                        {count}
                                                    </span>
                                                </button>
                                            ))}
                                        </div>
                                    </div>
                                )}
                            </section>
                        </aside>
                    </div>
                </div>
            </div>
        </AuthenticatedLayout>
    );
}
