import InputError from '@/components/InputError';
import PrimaryButton from '@/components/PrimaryButton';
import SecondaryButton from '@/components/SecondaryButton';
import AuthenticatedLayout from '@/layouts/AuthenticatedLayout';
import { Head } from '@inertiajs/react';
import { FormEvent, SyntheticEvent, useMemo, useRef, useState } from 'react';

type TransformMode = 'tighten' | 'clearer' | 'friendlier' | 'direct' | 'bulletize' | 'fix_grammar' | 'tldr' | 'custom';
type CritiqueCategory = 'clarity' | 'tone' | 'conciseness' | 'grammar';
type DiffViewMode = 'inline' | 'side_by_side' | 'clean';

interface RewriteResponse {
    rewritten: string;
    mode: TransformMode;
    model: string;
}

interface CritiqueSuggestion {
    category: CritiqueCategory;
    issue: string;
    original: string;
    suggested: string;
}

interface CritiqueResult {
    readability: string;
    tone: string;
    suggestions: CritiqueSuggestion[];
}

interface CritiqueResponse {
    critique: CritiqueResult;
    model: string;
}

interface ErrorResponse {
    message?: string;
    errors?: Record<string, string[]>;
}

interface SelectionRange {
    start: number;
    end: number;
    text: string;
}

interface PendingRewrite {
    original: string;
    rewritten: string;
    mode: TransformMode;
    instruction?: string;
    selection: SelectionRange | null;
}

interface DiffToken {
    kind: 'equal' | 'add' | 'remove';
    value: string;
}

const TRANSFORMS: { mode: TransformMode; label: string }[] = [
    { mode: 'tighten', label: 'Tighten' },
    { mode: 'clearer', label: 'Clearer' },
    { mode: 'friendlier', label: 'Friendlier' },
    { mode: 'direct', label: 'More Direct' },
    { mode: 'bulletize', label: 'Bulletize' },
    { mode: 'fix_grammar', label: 'Fix Grammar' },
    { mode: 'tldr', label: 'TL;DR' },
];

const TRANSFORM_LABELS: Record<TransformMode, string> = {
    tighten: 'Tighten',
    clearer: 'Clearer',
    friendlier: 'Friendlier',
    direct: 'More Direct',
    bulletize: 'Bulletize',
    fix_grammar: 'Fix Grammar',
    tldr: 'TL;DR',
    custom: 'Custom edit',
};

const CATEGORY_BADGES: Record<CritiqueCategory, string> = {
    clarity: 'bg-blue-100 text-blue-800',
    tone: 'bg-purple-100 text-purple-800',
    conciseness: 'bg-amber-100 text-amber-800',
    grammar: 'bg-emerald-100 text-emerald-800',
};

const EXAMPLE_DRAFT =
    'Hi team,\n\nI just wanted to quickly reach out and kind of follow up on the search latency thing that we briefly talked about earlier this week in our meeting. Basically, I was thinking that it might maybe be a good idea for us to try switching over from LIKE queries to Postgres full-text search sometime soon, probably before the beta launch happens, if everyone feels okay with that. Also, I will try to run some benchmarks by Friday or so and share the results with everyone once I have them ready.\n\nThanks so much!';

function getCookie(name: string): string | null {
    const prefix = `${encodeURIComponent(name)}=`;
    const match = document.cookie.split('; ').find((entry) => entry.startsWith(prefix));

    return match ? decodeURIComponent(match.slice(prefix.length)) : null;
}

function getErrorMessage(payload: ErrorResponse | null, status: number): string {
    if (payload?.errors) {
        const firstFieldError = Object.values(payload.errors).flat()[0];

        if (firstFieldError) {
            return firstFieldError;
        }
    }

    if (payload?.message) {
        return payload.message;
    }

    return `Request failed with status ${status}.`;
}

function countWords(text: string): number {
    const trimmed = text.trim();

    return trimmed ? trimmed.split(/\s+/).length : 0;
}

function tokenizeWords(text: string): string[] {
    return text.match(/\s+|\S+/g) ?? [];
}

function computeWordDiff(original: string, rewritten: string): DiffToken[] {
    const a = tokenizeWords(original);
    const b = tokenizeWords(rewritten);

    // Guard against huge quadratic DP tables on very long documents.
    if (a.length * b.length > 160_000) {
        return [
            { kind: 'remove', value: original },
            { kind: 'add', value: rewritten },
        ];
    }

    const rows = a.length + 1;
    const cols = b.length + 1;
    const dp = new Int32Array(rows * cols);

    for (let i = a.length - 1; i >= 0; i--) {
        for (let j = b.length - 1; j >= 0; j--) {
            if (a[i] === b[j]) {
                dp[i * cols + j] = dp[(i + 1) * cols + (j + 1)] + 1;
            } else {
                const down = dp[(i + 1) * cols + j];
                const right = dp[i * cols + (j + 1)];
                dp[i * cols + j] = down >= right ? down : right;
            }
        }
    }

    const tokens: DiffToken[] = [];
    let i = 0;
    let j = 0;

    while (i < a.length && j < b.length) {
        if (a[i] === b[j]) {
            pushToken(tokens, 'equal', a[i]);
            i++;
            j++;
        } else if (dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)]) {
            pushToken(tokens, 'remove', a[i]);
            i++;
        } else {
            pushToken(tokens, 'add', b[j]);
            j++;
        }
    }

    while (i < a.length) {
        pushToken(tokens, 'remove', a[i++]);
    }
    while (j < b.length) {
        pushToken(tokens, 'add', b[j++]);
    }

    return tokens;
}

function pushToken(tokens: DiffToken[], kind: DiffToken['kind'], value: string) {
    const last = tokens[tokens.length - 1];

    if (last && last.kind === kind) {
        last.value += value;
    } else {
        tokens.push({ kind, value });
    }
}

export default function Studio({ model }: { model: string }) {
    const [draft, setDraft] = useState('');
    const [history, setHistory] = useState<string[]>([]);
    const [selection, setSelection] = useState<SelectionRange | null>(null);
    const [customInstruction, setCustomInstruction] = useState('');
    const [pendingRewrite, setPendingRewrite] = useState<PendingRewrite | null>(null);
    const [diffView, setDiffView] = useState<DiffViewMode>('inline');
    const [critique, setCritique] = useState<CritiqueResult | null>(null);
    const [activeAction, setActiveAction] = useState<string | null>(null);
    const [error, setError] = useState<string | null>(null);
    const [copied, setCopied] = useState(false);

    const textareaRef = useRef<HTMLTextAreaElement>(null);

    const isBusy = activeAction !== null;
    const draftWords = countWords(draft);

    const diffTokens = useMemo(() => {
        if (!pendingRewrite) {
            return [];
        }

        return computeWordDiff(pendingRewrite.original, pendingRewrite.rewritten);
    }, [pendingRewrite]);

    const updateSelection = (event: SyntheticEvent<HTMLTextAreaElement>) => {
        const target = event.currentTarget;
        const { selectionStart, selectionEnd, value } = target;

        if (selectionEnd > selectionStart) {
            const text = value.slice(selectionStart, selectionEnd);

            if (text.trim()) {
                setSelection({ start: selectionStart, end: selectionEnd, text });
                return;
            }
        }

        setSelection(null);
    };

    const postJson = async <T,>(url: string, body: Record<string, unknown>): Promise<T> => {
        const headers: Record<string, string> = {
            'Content-Type': 'application/json',
            Accept: 'application/json',
        };
        const xsrfToken = getCookie('XSRF-TOKEN');

        if (xsrfToken) {
            headers['X-XSRF-TOKEN'] = xsrfToken;
        }

        const response = await fetch(url, {
            method: 'POST',
            headers,
            body: JSON.stringify(body),
        });

        const payload = (await response.json().catch(() => null)) as T | ErrorResponse | null;

        if (!response.ok) {
            throw new Error(getErrorMessage(payload as ErrorResponse | null, response.status));
        }

        return payload as T;
    };

    const runRewrite = async (mode: TransformMode, instruction?: string) => {
        const trimmedDraft = draft.trim();

        if (!trimmedDraft || isBusy) {
            return;
        }

        const activeSelection =
            selection && draft.slice(selection.start, selection.end) === selection.text ? selection : null;
        const sourceText = activeSelection ? activeSelection.text : draft;

        setError(null);
        setActiveAction(mode);

        try {
            const payload = await postJson<RewriteResponse>('/studio/rewrites', {
                text: sourceText,
                mode,
                instruction: mode === 'custom' ? instruction?.trim() : undefined,
            });

            setPendingRewrite({
                original: sourceText,
                rewritten: payload.rewritten,
                mode,
                instruction: mode === 'custom' ? instruction?.trim() : undefined,
                selection: activeSelection,
            });
            setDiffView('inline');
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Could not rewrite text.');
        } finally {
            setActiveAction(null);
        }
    };

    const runCritique = async () => {
        if (!draft.trim() || isBusy) {
            return;
        }

        setError(null);
        setActiveAction('critique');

        try {
            const payload = await postJson<CritiqueResponse>('/studio/critiques', {
                text: draft,
            });

            setCritique(payload.critique);
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Could not critique draft.');
        } finally {
            setActiveAction(null);
        }
    };

    const handleCustomSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();

        if (!customInstruction.trim()) {
            return;
        }

        void runRewrite('custom', customInstruction);
    };

    const acceptRewrite = () => {
        if (!pendingRewrite) {
            return;
        }

        setHistory((prev) => [...prev.slice(-19), draft]);

        if (
            pendingRewrite.selection &&
            draft.slice(pendingRewrite.selection.start, pendingRewrite.selection.end) === pendingRewrite.selection.text
        ) {
            const { start, end } = pendingRewrite.selection;
            setDraft(`${draft.slice(0, start)}${pendingRewrite.rewritten}${draft.slice(end)}`);
        } else {
            setDraft(pendingRewrite.rewritten);
        }

        setPendingRewrite(null);
        setSelection(null);
        textareaRef.current?.focus();
    };

    const applyCritiqueSuggestion = (index: number, suggestion: CritiqueSuggestion) => {
        const position = draft.indexOf(suggestion.original);

        if (position === -1) {
            return;
        }

        setHistory((prev) => [...prev.slice(-19), draft]);
        setDraft(
            `${draft.slice(0, position)}${suggestion.suggested}${draft.slice(position + suggestion.original.length)}`,
        );

        setCritique((current) =>
            current
                ? {
                      ...current,
                      suggestions: current.suggestions.filter((_, i) => i !== index),
                  }
                : null,
        );
    };

    const handleUndo = () => {
        setHistory((prev) => {
            if (prev.length === 0) {
                return prev;
            }
            const previous = prev[prev.length - 1];
            setDraft(previous);
            setPendingRewrite(null);
            setSelection(null);
            return prev.slice(0, -1);
        });
    };

    const handleCopy = async (text: string) => {
        try {
            await navigator.clipboard.writeText(text);
            setCopied(true);
            window.setTimeout(() => setCopied(false), 1500);
        } catch {
            setError('Could not copy to clipboard.');
        }
    };

    const handleClear = () => {
        if (draft) {
            setHistory((prev) => [...prev.slice(-19), draft]);
        }
        setDraft('');
        setPendingRewrite(null);
        setCritique(null);
        setSelection(null);
        setError(null);
        textareaRef.current?.focus();
    };

    return (
        <AuthenticatedLayout
            header={
                <div className="flex flex-wrap items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                        <h2 className="text-xl font-semibold leading-tight text-gray-800">Writing Studio</h2>
                        <span className="inline-flex items-center rounded-full bg-gray-100 px-2.5 py-0.5 text-xs font-medium text-gray-700">
                            {model}
                        </span>
                    </div>

                    <div className="flex items-center gap-2">
                        <span className="text-xs text-gray-500">
                            {draftWords} {draftWords === 1 ? 'word' : 'words'} · {draft.length} chars
                        </span>

                        {history.length > 0 && (
                            <SecondaryButton type="button" onClick={handleUndo} disabled={isBusy}>
                                Undo ({history.length})
                            </SecondaryButton>
                        )}

                        {draft && (
                            <SecondaryButton type="button" onClick={handleClear} disabled={isBusy}>
                                Clear
                            </SecondaryButton>
                        )}
                    </div>
                </div>
            }
        >
            <Head title="Writing Studio" />

            <div className="py-8">
                <div className="mx-auto max-w-6xl space-y-6 px-4 sm:px-6 lg:px-8">
                    <div className="overflow-hidden rounded-lg bg-white shadow-sm">
                        <div className="p-5">
                            <div className="flex flex-wrap items-center justify-between gap-2">
                                <div className="flex items-center gap-2">
                                    <label htmlFor="studio-draft" className="text-sm font-medium text-gray-900">
                                        Your draft
                                    </label>
                                    {selection && (
                                        <span className="inline-flex items-center rounded-full bg-indigo-50 px-2.5 py-0.5 text-xs font-medium text-indigo-700">
                                            Transforming selection ({countWords(selection.text)} words)
                                        </span>
                                    )}
                                </div>

                                <div className="flex items-center gap-3">
                                    {!draft && (
                                        <button
                                            type="button"
                                            onClick={() => setDraft(EXAMPLE_DRAFT)}
                                            className="text-xs font-medium text-indigo-600 hover:text-indigo-500"
                                        >
                                            Try an example
                                        </button>
                                    )}
                                    {draft && (
                                        <button
                                            type="button"
                                            onClick={() => void handleCopy(draft)}
                                            className="text-xs font-medium text-gray-500 hover:text-gray-700"
                                        >
                                            {copied ? 'Copied!' : 'Copy draft'}
                                        </button>
                                    )}
                                </div>
                            </div>

                            <textarea
                                ref={textareaRef}
                                id="studio-draft"
                                value={draft}
                                onChange={(event) => {
                                    setDraft(event.target.value);
                                    setSelection(null);
                                }}
                                onSelect={updateSelection}
                                onKeyUp={updateSelection}
                                onMouseUp={updateSelection}
                                placeholder="Write or paste an email, PR description, Slack update, or rough paragraph. Highlight any snippet to edit just that part..."
                                rows={7}
                                disabled={isBusy}
                                className="mt-2 block w-full resize-y rounded-md border-gray-300 text-sm leading-relaxed shadow-sm focus:border-indigo-500 focus:ring-indigo-500 disabled:bg-gray-50"
                            />

                            <div className="mt-4 flex flex-wrap items-center gap-2">
                                {TRANSFORMS.map((transform) => {
                                    const active = activeAction === transform.mode;

                                    return (
                                        <button
                                            key={transform.mode}
                                            type="button"
                                            onClick={() => void runRewrite(transform.mode)}
                                            disabled={!draft.trim() || isBusy}
                                            className={`inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium transition disabled:cursor-not-allowed disabled:opacity-50 ${
                                                active
                                                    ? 'border-indigo-600 bg-indigo-600 text-white'
                                                    : 'border-gray-200 bg-gray-50 text-gray-700 hover:border-gray-300 hover:bg-gray-100'
                                            }`}
                                        >
                                            {active && (
                                                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-white" />
                                            )}
                                            {transform.label}
                                        </button>
                                    );
                                })}

                                <button
                                    type="button"
                                    onClick={() => void runCritique()}
                                    disabled={!draft.trim() || isBusy}
                                    className={`ms-auto inline-flex items-center gap-1.5 rounded-full border px-3 py-1.5 text-xs font-medium transition disabled:cursor-not-allowed disabled:opacity-50 ${
                                        activeAction === 'critique'
                                            ? 'border-gray-800 bg-gray-800 text-white'
                                            : 'border-indigo-200 bg-indigo-50 text-indigo-700 hover:border-indigo-300 hover:bg-indigo-100'
                                    }`}
                                >
                                    {activeAction === 'critique' ? 'Reviewing...' : 'Critique draft'}
                                </button>
                            </div>

                            <form onSubmit={handleCustomSubmit} className="mt-3 flex gap-2">
                                <input
                                    type="text"
                                    value={customInstruction}
                                    onChange={(event) => setCustomInstruction(event.target.value)}
                                    placeholder='Custom tweak — e.g. "Sound like a calm staff engineer" or "Cut by half"'
                                    disabled={!draft.trim() || isBusy}
                                    className="block w-full rounded-md border-gray-300 text-sm shadow-sm focus:border-indigo-500 focus:ring-indigo-500 disabled:bg-gray-50"
                                />
                                <SecondaryButton
                                    type="submit"
                                    disabled={!draft.trim() || !customInstruction.trim() || isBusy}
                                    className="shrink-0"
                                >
                                    {activeAction === 'custom' ? 'Applying...' : 'Apply'}
                                </SecondaryButton>
                            </form>

                            <InputError message={error ?? undefined} className="mt-3" />
                        </div>
                    </div>

                    {pendingRewrite && (
                        <section className="overflow-hidden rounded-lg bg-white shadow-sm ring-1 ring-indigo-100">
                            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-gray-100 bg-gray-50 px-5 py-3">
                                <div className="flex flex-wrap items-center gap-2 text-xs">
                                    <span className="font-semibold text-gray-900">
                                        {TRANSFORM_LABELS[pendingRewrite.mode]}
                                    </span>
                                    {pendingRewrite.instruction && (
                                        <span className="text-gray-500">“{pendingRewrite.instruction}”</span>
                                    )}
                                    <span className="rounded bg-white px-2 py-0.5 text-gray-500 ring-1 ring-gray-200">
                                        {countWords(pendingRewrite.original)} → {countWords(pendingRewrite.rewritten)}{' '}
                                        words
                                    </span>
                                </div>

                                <div className="inline-flex rounded-md bg-white p-0.5 text-xs shadow-sm ring-1 ring-gray-200">
                                    {(
                                        [
                                            { id: 'inline', label: 'Inline diff' },
                                            { id: 'side_by_side', label: 'Side by side' },
                                            { id: 'clean', label: 'Clean' },
                                        ] as { id: DiffViewMode; label: string }[]
                                    ).map((tab) => (
                                        <button
                                            key={tab.id}
                                            type="button"
                                            onClick={() => setDiffView(tab.id)}
                                            className={`rounded px-2.5 py-1 font-medium transition ${
                                                diffView === tab.id
                                                    ? 'bg-gray-800 text-white'
                                                    : 'text-gray-600 hover:text-gray-900'
                                            }`}
                                        >
                                            {tab.label}
                                        </button>
                                    ))}
                                </div>
                            </div>

                            <div className="p-5">
                                {diffView === 'inline' && (
                                    <div className="whitespace-pre-wrap rounded-md bg-gray-50 p-4 text-sm leading-7 text-gray-800">
                                        {diffTokens.map((token, index) => {
                                            if (token.kind === 'add') {
                                                return (
                                                    <ins
                                                        key={index}
                                                        className="rounded bg-emerald-100 px-0.5 text-emerald-900 no-underline"
                                                    >
                                                        {token.value}
                                                    </ins>
                                                );
                                            }
                                            if (token.kind === 'remove') {
                                                return (
                                                    <del
                                                        key={index}
                                                        className="rounded bg-red-100 px-0.5 text-red-800 line-through"
                                                    >
                                                        {token.value}
                                                    </del>
                                                );
                                            }
                                            return <span key={index}>{token.value}</span>;
                                        })}
                                    </div>
                                )}

                                {diffView === 'side_by_side' && (
                                    <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                        <div className="rounded-md border border-red-100 bg-red-50/50 p-4">
                                            <div className="mb-2 text-xs font-semibold uppercase tracking-wide text-red-700">
                                                Original
                                            </div>
                                            <p className="whitespace-pre-wrap text-sm leading-relaxed text-gray-800">
                                                {pendingRewrite.original}
                                            </p>
                                        </div>
                                        <div className="rounded-md border border-emerald-100 bg-emerald-50/50 p-4">
                                            <div className="mb-2 text-xs font-semibold uppercase tracking-wide text-emerald-700">
                                                Suggested
                                            </div>
                                            <p className="whitespace-pre-wrap text-sm leading-relaxed text-gray-900">
                                                {pendingRewrite.rewritten}
                                            </p>
                                        </div>
                                    </div>
                                )}

                                {diffView === 'clean' && (
                                    <div className="whitespace-pre-wrap rounded-md bg-gray-50 p-4 text-sm leading-relaxed text-gray-900">
                                        {pendingRewrite.rewritten}
                                    </div>
                                )}

                                <div className="mt-4 flex flex-wrap items-center justify-between gap-3">
                                    <div className="flex items-center gap-2">
                                        <PrimaryButton type="button" onClick={acceptRewrite}>
                                            {pendingRewrite.selection ? 'Replace selection' : 'Accept change'}
                                        </PrimaryButton>
                                        <SecondaryButton
                                            type="button"
                                            onClick={() => void handleCopy(pendingRewrite.rewritten)}
                                        >
                                            Copy result
                                        </SecondaryButton>
                                    </div>

                                    <div className="flex items-center gap-2">
                                        <SecondaryButton
                                            type="button"
                                            disabled={isBusy}
                                            onClick={() =>
                                                void runRewrite(pendingRewrite.mode, pendingRewrite.instruction)
                                            }
                                        >
                                            Try again
                                        </SecondaryButton>
                                        <button
                                            type="button"
                                            onClick={() => setPendingRewrite(null)}
                                            className="px-2 py-1 text-xs font-medium text-gray-500 hover:text-gray-700"
                                        >
                                            Keep original
                                        </button>
                                    </div>
                                </div>
                            </div>
                        </section>
                    )}

                    {critique && (
                        <section className="overflow-hidden rounded-lg bg-white shadow-sm">
                            <div className="flex flex-wrap items-center justify-between gap-3 border-b border-gray-100 px-5 py-4">
                                <div className="flex flex-wrap items-center gap-2">
                                    <h3 className="text-sm font-semibold text-gray-900">Draft critique</h3>
                                    <span className="rounded-full bg-gray-100 px-2.5 py-0.5 text-xs font-medium text-gray-700">
                                        Readability: {critique.readability}
                                    </span>
                                    <span className="rounded-full bg-gray-100 px-2.5 py-0.5 text-xs font-medium text-gray-700">
                                        Tone: {critique.tone}
                                    </span>
                                </div>
                                <button
                                    type="button"
                                    onClick={() => setCritique(null)}
                                    className="text-xs font-medium text-gray-400 hover:text-gray-600"
                                >
                                    Dismiss
                                </button>
                            </div>

                            {critique.suggestions.length === 0 ? (
                                <p className="p-5 text-sm text-gray-600">
                                    Looking sharp — no more concrete suggestions right now.
                                </p>
                            ) : (
                                <ul className="divide-y divide-gray-100">
                                    {critique.suggestions.map((suggestion, index) => {
                                        const canApply = draft.includes(suggestion.original);

                                        return (
                                            <li
                                                key={`${suggestion.original}-${index}`}
                                                className="flex flex-col gap-3 p-5 sm:flex-row sm:items-start sm:justify-between"
                                            >
                                                <div className="min-w-0 flex-1 space-y-2">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span
                                                            className={`rounded-full px-2 py-0.5 text-xs font-medium capitalize ${CATEGORY_BADGES[suggestion.category]}`}
                                                        >
                                                            {suggestion.category}
                                                        </span>
                                                        <span className="text-sm font-medium text-gray-900">
                                                            {suggestion.issue}
                                                        </span>
                                                    </div>

                                                    <div className="flex flex-wrap items-center gap-2 text-xs">
                                                        <span className="rounded bg-red-50 px-2 py-1 text-red-800 line-through">
                                                            {suggestion.original}
                                                        </span>
                                                        <span className="text-gray-400">→</span>
                                                        <span className="rounded bg-emerald-50 px-2 py-1 text-emerald-900">
                                                            {suggestion.suggested}
                                                        </span>
                                                    </div>
                                                </div>

                                                <SecondaryButton
                                                    type="button"
                                                    disabled={!canApply}
                                                    onClick={() => applyCritiqueSuggestion(index, suggestion)}
                                                    className="shrink-0"
                                                >
                                                    {canApply ? 'Apply' : 'Changed'}
                                                </SecondaryButton>
                                            </li>
                                        );
                                    })}
                                </ul>
                            )}
                        </section>
                    )}
                </div>
            </div>
        </AuthenticatedLayout>
    );
}
