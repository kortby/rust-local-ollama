import { Head, Link, router, useForm, usePoll } from '@inertiajs/react';
import { FormEvent, useEffect, useState } from 'react';

type Tab = 'overview' | 'explorer' | 'groups' | 'investigations' | 'settings';
type LogSeverity = 'error' | 'warning' | 'info' | 'debug' | 'unknown';
type SourceStatus = 'queued' | 'ingesting' | 'ready' | 'failed';
type InvestigationStatus = 'pending' | 'running' | 'ready' | 'failed';
type ConfidenceLevel = 'low' | 'medium' | 'high';

interface TimelineBucket {
    bucket: string;
    errors: number;
    warnings: number;
    info: number;
}

interface LogSource {
    id: number;
    display_name: string;
    byte_size: number;
    bytes_processed: number;
    status: SourceStatus;
    total_lines: number;
    error_count: number;
    warning_count: number;
    info_count: number;
    malformed_count: number;
    services: string[];
    error_message: string | null;
    ingested_at: string | null;
    created_at: string;
}

interface CorrelationSummary {
    group_id: number;
    signature: string;
    service: string | null;
    severity: LogSeverity;
    occurrence_count: number;
    basis: string;
    detail: string;
}

interface ErrorGroupView {
    id: number;
    log_source_id: number;
    source_name: string;
    fingerprint: string;
    signature: string;
    sample_message: string;
    severity: LogSeverity;
    service: string | null;
    occurrence_count: number;
    first_seen_at: string | null;
    last_seen_at: string | null;
    is_spike: boolean;
    spike_note: string | null;
    correlations: CorrelationSummary[];
    investigation_count: number;
}

interface LogEntry {
    id: number;
    log_source_id: number;
    error_group_id: number | null;
    line_number: number;
    severity: LogSeverity;
    service: string | null;
    timestamp: string | null;
    message: string;
    raw_line: string;
    trace_id: string | null;
    request_id: string | null;
    is_malformed: boolean;
}

interface InvestigationEntryPreview {
    id: number;
    line_number: number;
    severity: LogSeverity;
    service: string | null;
    timestamp: string | null;
    message: string;
    raw_line: string;
}

interface InvestigationView {
    id: number;
    error_group_id: number;
    group_signature: string;
    group_service: string | null;
    fingerprint: string;
    model: string;
    status: InvestigationStatus;
    summary: string | null;
    symptoms: string[];
    root_causes: string[];
    confidence: ConfidenceLevel | null;
    confidence_reason: string | null;
    supporting_entries: InvestigationEntryPreview[];
    next_steps: string[];
    possible_solutions: string[];
    occurrence_count_at_run: number;
    current_fingerprint_total: number;
    previous_investigation_count: number;
    error_message: string | null;
    created_at: string;
}

interface OverviewStats {
    total_lines: number;
    error_count: number;
    warning_count: number;
    info_count: number;
    malformed_count: number;
    source_count: number;
    group_count: number;
    spike_count: number;
    timeline: TimelineBucket[];
}

interface OllamaStatusResponse {
    connected: boolean;
    url: string;
    models: string[];
    error: string | null;
}

interface LogMindFilters {
    tab: Tab | null;
    q: string | null;
    severity: LogSeverity | null;
    service: string | null;
    source_id: number | null;
    from: string | null;
    to: string | null;
    group_id: number | null;
}

interface LogMindProps {
    sources: LogSource[];
    overview: OverviewStats;
    groups: ErrorGroupView[];
    entries: LogEntry[];
    investigations: InvestigationView[];
    services: string[];
    activeCount: number;
    settings: {
        ollamaUrl: string;
        ollamaModel: string;
    };
    filters: LogMindFilters;
}

const SEVERITY_BADGE: Record<LogSeverity, string> = {
    error: 'bg-red-500/15 text-red-400 border-red-500/30',
    warning: 'bg-amber-500/15 text-amber-300 border-amber-500/30',
    info: 'bg-sky-500/15 text-sky-300 border-sky-500/30',
    debug: 'bg-zinc-800 text-zinc-400 border-zinc-700',
    unknown: 'bg-fuchsia-500/15 text-fuchsia-300 border-fuchsia-500/30',
};

const CONFIDENCE_BADGE: Record<ConfidenceLevel, string> = {
    high: 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30',
    medium: 'bg-amber-500/15 text-amber-300 border-amber-500/30',
    low: 'bg-zinc-800 text-zinc-300 border-zinc-700',
};

function formatTime(iso: string | null): string {
    if (!iso) return '—';
    const date = new Date(iso);
    if (Number.isNaN(date.getTime())) return iso;
    return date.toLocaleString(undefined, {
        month: 'short',
        day: 'numeric',
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
    });
}

function formatBytes(bytes: number): string {
    if (bytes < 1024) return `${bytes} B`;
    if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
    return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

export default function LogMind({
    sources,
    overview,
    groups,
    entries,
    investigations,
    services,
    activeCount,
    settings,
    filters,
}: LogMindProps) {
    const initialTab: Tab =
        filters.tab && ['overview', 'explorer', 'groups', 'investigations', 'settings'].includes(filters.tab)
            ? filters.tab
            : 'overview';

    const [activeTab, setActiveTab] = useState<Tab>(initialTab);
    const [showUpload, setShowUpload] = useState(sources.length === 0);
    const [expandedEntryId, setExpandedEntryId] = useState<number | null>(null);
    const [selectedInvestigationId, setSelectedInvestigationId] = useState<number | null>(
        investigations[0]?.id ?? null,
    );

    const [searchQ, setSearchQ] = useState(filters.q ?? '');
    const [severityFilter, setSeverityFilter] = useState<string>(filters.severity ?? '');
    const [serviceFilter, setServiceFilter] = useState<string>(filters.service ?? '');
    const [sourceFilter, setSourceFilter] = useState<string>(filters.source_id ? String(filters.source_id) : '');
    const [fromFilter, setFromFilter] = useState(filters.from ?? '');
    const [toFilter, setToFilter] = useState(filters.to ?? '');

    const [ollamaStatus, setOllamaStatus] = useState<OllamaStatusResponse | null>(null);
    const [checkingOllama, setCheckingOllama] = useState(false);

    const uploadForm = useForm<{ file: File | null }>({ file: null });
    const settingsForm = useForm({
        ollama_url: settings.ollamaUrl,
        ollama_model: settings.ollamaModel,
    });

    const { start, stop } = usePoll(
        2000,
        { only: ['sources', 'overview', 'groups', 'entries', 'investigations', 'services', 'activeCount'] },
        { autoStart: false },
    );

    useEffect(() => {
        if (activeCount > 0) {
            start();
        } else {
            stop();
        }
    }, [activeCount, start, stop]);

    useEffect(() => {
        if (filters.tab && ['overview', 'explorer', 'groups', 'investigations', 'settings'].includes(filters.tab)) {
            setActiveTab(filters.tab);
        }
    }, [filters.tab]);

    useEffect(() => {
        if (investigations.length > 0 && !investigations.some((item) => item.id === selectedInvestigationId)) {
            setSelectedInvestigationId(investigations[0].id);
        }
    }, [investigations, selectedInvestigationId]);

    const navigateWithFilters = (overrides: Record<string, string | null | undefined>) => {
        const params: Record<string, string> = {};
        const merged: Record<string, string | null | undefined> = {
            tab: activeTab,
            q: searchQ || null,
            severity: severityFilter || null,
            service: serviceFilter || null,
            source_id: sourceFilter || null,
            from: fromFilter || null,
            to: toFilter || null,
            ...overrides,
        };

        for (const [key, value] of Object.entries(merged)) {
            if (value && value.trim()) {
                params[key] = value.trim();
            }
        }

        router.get('/logmind', params, {
            preserveState: true,
            preserveScroll: true,
            replace: true,
        });
    };

    const switchTab = (tab: Tab) => {
        setActiveTab(tab);
        navigateWithFilters({ tab });
    };

    const handleUploadSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        if (!uploadForm.data.file) return;

        uploadForm.post('/logmind/sources', {
            forceFormData: true,
            preserveScroll: true,
            onSuccess: () => {
                uploadForm.reset('file');
                setShowUpload(false);
                setActiveTab('overview');
            },
        });
    };

    const handleExplorerSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        navigateWithFilters({ tab: 'explorer', group_id: null });
    };

    const clearExplorerFilters = () => {
        setSearchQ('');
        setSeverityFilter('');
        setServiceFilter('');
        setSourceFilter('');
        setFromFilter('');
        setToFilter('');
        router.get('/logmind', { tab: 'explorer' }, { preserveState: true, replace: true });
    };

    const viewGroupEntries = (groupId: number) => {
        setActiveTab('explorer');
        router.get('/logmind', { tab: 'explorer', group_id: String(groupId) }, { preserveState: true });
    };

    const startInvestigation = (groupId: number) => {
        router.post(`/logmind/groups/${groupId}/investigations`, {}, { preserveScroll: true });
    };

    const deleteSource = (sourceId: number) => {
        router.delete(`/logmind/sources/${sourceId}`, { preserveScroll: true });
    };

    const deleteInvestigation = (investigationId: number) => {
        router.delete(`/logmind/investigations/${investigationId}`, { preserveScroll: true });
    };

    const checkOllama = async () => {
        setCheckingOllama(true);
        try {
            const response = await fetch('/logmind/ollama/status', {
                headers: { Accept: 'application/json' },
            });
            const data = (await response.json()) as OllamaStatusResponse;
            setOllamaStatus(data);
        } catch {
            setOllamaStatus({
                connected: false,
                url: settingsForm.data.ollama_url,
                models: [],
                error: 'Could not reach the LogMind status endpoint.',
            });
        } finally {
            setCheckingOllama(false);
        }
    };

    const handleSettingsSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        settingsForm.patch('/logmind/settings', {
            preserveScroll: true,
            onSuccess: () => void checkOllama(),
        });
    };

    const maxTimelineTotal = Math.max(
        1,
        ...overview.timeline.map((bucket) => bucket.errors + bucket.warnings + bucket.info),
    );
    const selectedInvestigation =
        investigations.find((item) => item.id === selectedInvestigationId) ?? investigations[0] ?? null;

    return (
        <div className="min-h-screen bg-zinc-950 text-zinc-100">
            <Head title="LogMind — Local AI Log Investigator" />

            <header className="sticky top-0 z-20 border-b border-zinc-800/80 bg-zinc-950/90 backdrop-blur">
                <div className="mx-auto flex h-14 max-w-7xl items-center justify-between gap-4 px-4 sm:px-6 lg:px-8">
                    <div className="flex items-center gap-6">
                        <div className="flex items-center gap-2.5">
                            <span className="h-2 w-2 rounded-full bg-emerald-400" />
                            <span className="font-mono text-sm font-semibold tracking-tight text-zinc-100">
                                LogMind
                            </span>
                            <span className="hidden rounded border border-zinc-800 bg-zinc-900 px-1.5 py-0.5 font-mono text-[10px] text-zinc-400 sm:inline">
                                {settings.ollamaModel}
                            </span>
                        </div>

                        <nav className="hidden items-center gap-1 md:flex">
                            {(
                                [
                                    ['overview', 'Overview'],
                                    ['explorer', 'Log Explorer'],
                                    ['groups', `Error Groups (${groups.length})`],
                                    ['investigations', `Investigations (${investigations.length})`],
                                    ['settings', 'Settings'],
                                ] as [Tab, string][]
                            ).map(([id, label]) => (
                                <button
                                    key={id}
                                    type="button"
                                    onClick={() => switchTab(id)}
                                    className={`rounded-md px-3 py-1.5 text-xs font-medium transition ${
                                        activeTab === id
                                            ? 'bg-zinc-800 text-zinc-100'
                                            : 'text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200'
                                    }`}
                                >
                                    {label}
                                </button>
                            ))}
                        </nav>
                    </div>

                    <div className="flex items-center gap-3">
                        {activeCount > 0 && (
                            <span className="inline-flex items-center gap-1.5 rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-0.5 text-[11px] font-medium text-emerald-300">
                                <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                                Processing ({activeCount})
                            </span>
                        )}
                        <button
                            type="button"
                            onClick={() => setShowUpload((open) => !open)}
                            className="rounded-md bg-zinc-100 px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-white"
                        >
                            {showUpload ? 'Close import' : 'Import log'}
                        </button>
                        <Link href="/dashboard" className="text-xs text-zinc-500 transition hover:text-zinc-300">
                            Back to app
                        </Link>
                    </div>
                </div>

                <div className="flex gap-1 overflow-x-auto border-t border-zinc-900 px-4 py-2 md:hidden">
                    {(
                        [
                            ['overview', 'Overview'],
                            ['explorer', 'Explorer'],
                            ['groups', 'Groups'],
                            ['investigations', 'Investigations'],
                            ['settings', 'Settings'],
                        ] as [Tab, string][]
                    ).map(([id, label]) => (
                        <button
                            key={id}
                            type="button"
                            onClick={() => switchTab(id)}
                            className={`shrink-0 rounded-md px-2.5 py-1 text-xs font-medium ${
                                activeTab === id ? 'bg-zinc-800 text-zinc-100' : 'text-zinc-400'
                            }`}
                        >
                            {label}
                        </button>
                    ))}
                </div>
            </header>

            <main className="mx-auto max-w-7xl space-y-6 px-4 py-6 sm:px-6 lg:px-8">
                {showUpload && (
                    <section className="rounded-lg border border-zinc-800 bg-zinc-900/60 p-5">
                        <div className="flex flex-wrap items-start justify-between gap-4">
                            <div>
                                <h2 className="text-sm font-semibold text-zinc-100">Import log file</h2>
                                <p className="mt-1 text-xs text-zinc-400">
                                    Accepts plain-text and JSON/JSONL logs up to 100 MB (`.log`, `.txt`, `.json`,
                                    `.jsonl`, `.ndjson`, `.csv`). Files are streamed incrementally off the request
                                    thread and never executed.
                                </p>
                            </div>
                        </div>

                        <form onSubmit={handleUploadSubmit} className="mt-4 flex flex-wrap items-center gap-3">
                            <input
                                type="file"
                                accept=".log,.txt,.json,.jsonl,.ndjson,.csv"
                                onChange={(event) => uploadForm.setData('file', event.target.files?.[0] ?? null)}
                                className="block max-w-md flex-1 rounded-md border border-zinc-700 bg-zinc-950 px-3 py-2 text-xs text-zinc-300 file:mr-3 file:rounded file:border-0 file:bg-zinc-800 file:px-2.5 file:py-1 file:text-xs file:font-medium file:text-zinc-100 hover:file:bg-zinc-700"
                            />
                            <button
                                type="submit"
                                disabled={!uploadForm.data.file || uploadForm.processing}
                                className="rounded-md bg-emerald-500 px-4 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-emerald-400 disabled:cursor-not-allowed disabled:opacity-40"
                            >
                                {uploadForm.processing ? 'Uploading...' : 'Start ingestion'}
                            </button>
                        </form>

                        {uploadForm.errors.file && (
                            <p className="mt-2 text-xs text-red-400">{uploadForm.errors.file}</p>
                        )}
                    </section>
                )}

                {activeTab === 'overview' && (
                    <div className="space-y-6">
                        <div className="grid grid-cols-2 gap-3 sm:grid-cols-3 lg:grid-cols-5">
                            {[
                                { label: 'Log entries', value: overview.total_lines, tone: 'text-zinc-100' },
                                { label: 'Errors', value: overview.error_count, tone: 'text-red-400' },
                                { label: 'Warnings', value: overview.warning_count, tone: 'text-amber-300' },
                                { label: 'Error groups', value: overview.group_count, tone: 'text-zinc-100' },
                                { label: 'Spikes detected', value: overview.spike_count, tone: 'text-rose-400' },
                            ].map((stat) => (
                                <div key={stat.label} className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-4">
                                    <div className="text-[11px] uppercase tracking-wider text-zinc-500">
                                        {stat.label}
                                    </div>
                                    <div className={`mt-1 font-mono text-2xl font-semibold ${stat.tone}`}>
                                        {stat.value.toLocaleString()}
                                    </div>
                                </div>
                            ))}
                        </div>

                        <section className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-5">
                            <div className="flex items-center justify-between">
                                <h2 className="text-sm font-semibold text-zinc-100">Error & warning frequency</h2>
                                <span className="font-mono text-[11px] text-zinc-500">
                                    {overview.malformed_count > 0
                                        ? `${overview.malformed_count} malformed lines preserved`
                                        : '1-minute buckets'}
                                </span>
                            </div>

                            {overview.timeline.length === 0 ? (
                                <p className="mt-6 text-xs text-zinc-500">No timestamped log entries ingested yet.</p>
                            ) : (
                                <div className="mt-4 flex h-32 items-end gap-1 overflow-x-auto pb-1">
                                    {overview.timeline.map((bucket) => {
                                        const total = bucket.errors + bucket.warnings + bucket.info;
                                        const errHeight = Math.round((bucket.errors / maxTimelineTotal) * 100);
                                        const warnHeight = Math.round((bucket.warnings / maxTimelineTotal) * 100);
                                        const infoHeight = Math.round((bucket.info / maxTimelineTotal) * 100);

                                        return (
                                            <div
                                                key={bucket.bucket}
                                                title={`${formatTime(bucket.bucket)} — ${bucket.errors} errors, ${bucket.warnings} warnings, ${bucket.info} info`}
                                                className="flex h-full min-w-[8px] flex-1 flex-col justify-end gap-px"
                                            >
                                                {bucket.errors > 0 && (
                                                    <div
                                                        className="w-full rounded-t-sm bg-red-500/80"
                                                        style={{ height: `${Math.max(4, errHeight)}%` }}
                                                    />
                                                )}
                                                {bucket.warnings > 0 && (
                                                    <div
                                                        className="w-full bg-amber-400/70"
                                                        style={{ height: `${Math.max(3, warnHeight)}%` }}
                                                    />
                                                )}
                                                {bucket.info > 0 && total > 0 && (
                                                    <div
                                                        className="w-full bg-zinc-700/80"
                                                        style={{ height: `${Math.max(2, infoHeight)}%` }}
                                                    />
                                                )}
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </section>

                        <div className="grid grid-cols-1 gap-6 lg:grid-cols-2">
                            <section className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-5">
                                <div className="flex items-center justify-between">
                                    <h2 className="text-sm font-semibold text-zinc-100">Most common error groups</h2>
                                    <button
                                        type="button"
                                        onClick={() => switchTab('groups')}
                                        className="text-xs text-zinc-400 hover:text-zinc-200"
                                    >
                                        View all →
                                    </button>
                                </div>

                                {groups.length === 0 ? (
                                    <p className="mt-4 text-xs text-zinc-500">
                                        Import a log file to detect recurring errors and anomalies.
                                    </p>
                                ) : (
                                    <ul className="mt-3 divide-y divide-zinc-800">
                                        {groups.slice(0, 6).map((group) => (
                                            <li key={group.id} className="flex items-start justify-between gap-3 py-3">
                                                <div className="min-w-0 flex-1">
                                                    <div className="flex flex-wrap items-center gap-2">
                                                        <span
                                                            className={`rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase ${SEVERITY_BADGE[group.severity]}`}
                                                        >
                                                            {group.severity}
                                                        </span>
                                                        {group.service && (
                                                            <span className="font-mono text-[11px] text-zinc-400">
                                                                {group.service}
                                                            </span>
                                                        )}
                                                        {group.is_spike && (
                                                            <span className="rounded border border-rose-500/40 bg-rose-500/15 px-1.5 py-0.5 text-[10px] font-medium text-rose-300">
                                                                SPIKE
                                                            </span>
                                                        )}
                                                    </div>
                                                    <p className="mt-1 truncate font-mono text-xs text-zinc-200">
                                                        {group.signature}
                                                    </p>
                                                </div>
                                                <div className="flex shrink-0 items-center gap-3">
                                                    <span className="font-mono text-xs font-semibold text-zinc-100">
                                                        {group.occurrence_count}×
                                                    </span>
                                                    <button
                                                        type="button"
                                                        onClick={() => startInvestigation(group.id)}
                                                        className="rounded border border-zinc-700 px-2 py-1 text-[11px] text-zinc-300 hover:border-zinc-500 hover:text-white"
                                                    >
                                                        Investigate
                                                    </button>
                                                </div>
                                            </li>
                                        ))}
                                    </ul>
                                )}
                            </section>

                            <section className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-5">
                                <h2 className="text-sm font-semibold text-zinc-100">Imported log sources</h2>

                                {sources.length === 0 ? (
                                    <p className="mt-4 text-xs text-zinc-500">No files uploaded yet.</p>
                                ) : (
                                    <ul className="mt-3 divide-y divide-zinc-800">
                                        {sources.map((source) => {
                                            const progress =
                                                source.byte_size > 0
                                                    ? Math.min(
                                                          100,
                                                          Math.round((source.bytes_processed / source.byte_size) * 100),
                                                      )
                                                    : source.status === 'ready'
                                                      ? 100
                                                      : 0;

                                            return (
                                                <li key={source.id} className="space-y-2 py-3">
                                                    <div className="flex items-start justify-between gap-2">
                                                        <div className="min-w-0">
                                                            <div className="truncate font-mono text-xs font-medium text-zinc-200">
                                                                {source.display_name}
                                                            </div>
                                                            <div className="mt-0.5 text-[11px] text-zinc-500">
                                                                {formatBytes(source.byte_size)} ·{' '}
                                                                {source.total_lines.toLocaleString()} lines ·{' '}
                                                                {source.error_count} errors · {source.warning_count}{' '}
                                                                warnings
                                                            </div>
                                                        </div>
                                                        <div className="flex shrink-0 items-center gap-2">
                                                            <span className="rounded border border-zinc-700 bg-zinc-800 px-1.5 py-0.5 font-mono text-[10px] uppercase text-zinc-300">
                                                                {source.status}
                                                            </span>
                                                            <button
                                                                type="button"
                                                                onClick={() => deleteSource(source.id)}
                                                                className="text-[11px] text-zinc-500 hover:text-red-400"
                                                            >
                                                                Delete
                                                            </button>
                                                        </div>
                                                    </div>

                                                    {(source.status === 'queued' || source.status === 'ingesting') && (
                                                        <div className="h-1.5 overflow-hidden rounded-full bg-zinc-800">
                                                            <div
                                                                className="h-full bg-emerald-400 transition-all"
                                                                style={{ width: `${progress}%` }}
                                                            />
                                                        </div>
                                                    )}

                                                    {source.error_message && (
                                                        <p className="text-xs text-red-400">{source.error_message}</p>
                                                    )}
                                                </li>
                                            );
                                        })}
                                    </ul>
                                )}
                            </section>
                        </div>
                    </div>
                )}

                {activeTab === 'explorer' && (
                    <div className="space-y-4">
                        <form
                            onSubmit={handleExplorerSubmit}
                            className="grid grid-cols-1 gap-2 rounded-lg border border-zinc-800 bg-zinc-900/50 p-4 sm:grid-cols-2 lg:grid-cols-6"
                        >
                            <input
                                type="search"
                                value={searchQ}
                                onChange={(event) => setSearchQ(event.target.value)}
                                placeholder="Search keywords..."
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-500 focus:border-zinc-500 focus:ring-0 lg:col-span-2"
                            />
                            <select
                                value={severityFilter}
                                onChange={(event) => setSeverityFilter(event.target.value)}
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-zinc-500 focus:ring-0"
                            >
                                <option value="">All severities</option>
                                <option value="error">Error</option>
                                <option value="warning">Warning</option>
                                <option value="info">Info</option>
                                <option value="debug">Debug</option>
                                <option value="unknown">Unknown</option>
                            </select>
                            <select
                                value={serviceFilter}
                                onChange={(event) => setServiceFilter(event.target.value)}
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-zinc-500 focus:ring-0"
                            >
                                <option value="">All services</option>
                                {services.map((service) => (
                                    <option key={service} value={service}>
                                        {service}
                                    </option>
                                ))}
                            </select>
                            <select
                                value={sourceFilter}
                                onChange={(event) => setSourceFilter(event.target.value)}
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-200 focus:border-zinc-500 focus:ring-0"
                            >
                                <option value="">All sources</option>
                                {sources.map((source) => (
                                    <option key={source.id} value={String(source.id)}>
                                        {source.display_name}
                                    </option>
                                ))}
                            </select>
                            <div className="flex gap-2">
                                <button
                                    type="submit"
                                    className="flex-1 rounded-md bg-zinc-100 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-white"
                                >
                                    Filter
                                </button>
                                <button
                                    type="button"
                                    onClick={clearExplorerFilters}
                                    className="rounded-md border border-zinc-700 px-2.5 py-1.5 text-xs text-zinc-400 hover:text-zinc-200"
                                >
                                    Reset
                                </button>
                            </div>
                            <input
                                type="datetime-local"
                                value={fromFilter}
                                onChange={(event) => setFromFilter(event.target.value)}
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-300 focus:border-zinc-500 focus:ring-0 lg:col-span-3"
                            />
                            <input
                                type="datetime-local"
                                value={toFilter}
                                onChange={(event) => setToFilter(event.target.value)}
                                className="rounded-md border border-zinc-700 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-300 focus:border-zinc-500 focus:ring-0 lg:col-span-3"
                            />
                        </form>

                        <div className="overflow-hidden rounded-lg border border-zinc-800 bg-zinc-900/40">
                            <div className="flex items-center justify-between border-b border-zinc-800 px-4 py-2 text-[11px] text-zinc-500">
                                <span>Showing {entries.length} log entries (latest 200 matching)</span>
                                {filters.group_id && (
                                    <button
                                        type="button"
                                        onClick={clearExplorerFilters}
                                        className="text-emerald-400 hover:underline"
                                    >
                                        Filtered by error group #{filters.group_id} ×
                                    </button>
                                )}
                            </div>

                            {entries.length === 0 ? (
                                <p className="p-8 text-center text-xs text-zinc-500">
                                    No log entries match your current filters.
                                </p>
                            ) : (
                                <div className="divide-y divide-zinc-800/80 font-mono text-xs">
                                    {entries.map((entry) => {
                                        const isExpanded = expandedEntryId === entry.id;
                                        return (
                                            <div key={entry.id} className="hover:bg-zinc-900/80">
                                                <button
                                                    type="button"
                                                    onClick={() => setExpandedEntryId(isExpanded ? null : entry.id)}
                                                    className="flex w-full items-start gap-3 px-4 py-2.5 text-left"
                                                >
                                                    <span className="w-12 shrink-0 text-[11px] text-zinc-600">
                                                        #{entry.id}
                                                    </span>
                                                    <span
                                                        className={`w-16 shrink-0 rounded border px-1.5 py-0.5 text-center text-[10px] uppercase ${SEVERITY_BADGE[entry.severity]}`}
                                                    >
                                                        {entry.severity}
                                                    </span>
                                                    <span className="hidden w-36 shrink-0 text-[11px] text-zinc-500 sm:inline">
                                                        {formatTime(entry.timestamp)}
                                                    </span>
                                                    <span className="hidden w-28 shrink-0 truncate text-[11px] text-zinc-400 md:inline">
                                                        {entry.service ?? '—'}
                                                    </span>
                                                    <span className="min-w-0 flex-1 break-words text-zinc-200">
                                                        {entry.message}
                                                    </span>
                                                    {entry.is_malformed && (
                                                        <span className="shrink-0 rounded bg-fuchsia-500/15 px-1.5 py-0.5 text-[10px] text-fuchsia-300">
                                                            MALFORMED
                                                        </span>
                                                    )}
                                                </button>
                                                {isExpanded && (
                                                    <div className="space-y-2 border-t border-zinc-800/60 bg-zinc-950 px-4 py-3 text-[11px]">
                                                        <div className="flex flex-wrap gap-3 text-zinc-400">
                                                            <span>line: {entry.line_number}</span>
                                                            {entry.trace_id && <span>trace_id: {entry.trace_id}</span>}
                                                            {entry.request_id && (
                                                                <span>request_id: {entry.request_id}</span>
                                                            )}
                                                        </div>
                                                        <pre className="overflow-x-auto whitespace-pre-wrap rounded border border-zinc-800 bg-zinc-900 p-3 text-zinc-300">
                                                            {entry.raw_line}
                                                        </pre>
                                                    </div>
                                                )}
                                            </div>
                                        );
                                    })}
                                </div>
                            )}
                        </div>
                    </div>
                )}

                {activeTab === 'groups' && (
                    <div className="space-y-4">
                        <p className="text-xs text-zinc-400">
                            Similar errors are normalized and grouped deterministically. Related events reflect shared
                            identifiers or overlapping time windows —{' '}
                            <strong className="text-zinc-200">correlation, not confirmed causation</strong>.
                        </p>

                        {groups.length === 0 ? (
                            <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-10 text-center text-xs text-zinc-500">
                                No error or warning groups detected yet.
                            </div>
                        ) : (
                            <div className="space-y-3">
                                {groups.map((group) => (
                                    <article
                                        key={group.id}
                                        className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-5"
                                    >
                                        <div className="flex flex-wrap items-start justify-between gap-4">
                                            <div className="min-w-0 flex-1 space-y-1.5">
                                                <div className="flex flex-wrap items-center gap-2">
                                                    <span
                                                        className={`rounded border px-1.5 py-0.5 font-mono text-[10px] uppercase ${SEVERITY_BADGE[group.severity]}`}
                                                    >
                                                        {group.severity}
                                                    </span>
                                                    {group.service && (
                                                        <span className="font-mono text-xs text-zinc-300">
                                                            {group.service}
                                                        </span>
                                                    )}
                                                    <span className="font-mono text-xs font-semibold text-zinc-100">
                                                        {group.occurrence_count} occurrences
                                                    </span>
                                                    {group.is_spike && (
                                                        <span className="rounded border border-rose-500/40 bg-rose-500/15 px-1.5 py-0.5 text-[10px] font-medium text-rose-300">
                                                            SPIKE · {group.spike_note}
                                                        </span>
                                                    )}
                                                </div>

                                                <h3 className="break-words font-mono text-sm font-medium text-zinc-100">
                                                    {group.signature}
                                                </h3>
                                                <p className="truncate text-xs text-zinc-500">
                                                    Sample: {group.sample_message}
                                                </p>
                                                <div className="flex flex-wrap gap-4 text-[11px] text-zinc-500">
                                                    <span>Source: {group.source_name}</span>
                                                    <span>First: {formatTime(group.first_seen_at)}</span>
                                                    <span>Last: {formatTime(group.last_seen_at)}</span>
                                                    {group.investigation_count > 0 && (
                                                        <span className="text-emerald-400">
                                                            {group.investigation_count} saved investigation
                                                            {group.investigation_count === 1 ? '' : 's'}
                                                        </span>
                                                    )}
                                                </div>
                                            </div>

                                            <div className="flex shrink-0 items-center gap-2">
                                                <button
                                                    type="button"
                                                    onClick={() => viewGroupEntries(group.id)}
                                                    className="rounded-md border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:border-zinc-500 hover:text-white"
                                                >
                                                    View logs
                                                </button>
                                                <button
                                                    type="button"
                                                    onClick={() => startInvestigation(group.id)}
                                                    className="rounded-md bg-emerald-500 px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-emerald-400"
                                                >
                                                    Investigate with AI
                                                </button>
                                            </div>
                                        </div>

                                        {group.correlations.length > 0 && (
                                            <div className="mt-4 border-t border-zinc-800 pt-3">
                                                <div className="mb-2 text-[10px] font-semibold uppercase tracking-wider text-zinc-500">
                                                    Correlated events (not confirmed causation)
                                                </div>
                                                <div className="flex flex-wrap gap-2">
                                                    {group.correlations.map((corr) => (
                                                        <button
                                                            key={`${group.id}-${corr.group_id}`}
                                                            type="button"
                                                            onClick={() => viewGroupEntries(corr.group_id)}
                                                            className="rounded border border-zinc-700 bg-zinc-950 px-2.5 py-1 text-left text-[11px] hover:border-zinc-500"
                                                        >
                                                            <span className="font-mono text-zinc-200">
                                                                {corr.service ?? 'unknown'}:{' '}
                                                                {corr.signature.slice(0, 48)}
                                                            </span>
                                                            <span className="ml-2 text-zinc-500">({corr.detail})</span>
                                                        </button>
                                                    ))}
                                                </div>
                                            </div>
                                        )}
                                    </article>
                                ))}
                            </div>
                        )}
                    </div>
                )}

                {activeTab === 'investigations' && (
                    <div className="grid grid-cols-1 gap-6 lg:grid-cols-12">
                        <aside className="space-y-2 lg:col-span-4">
                            <h2 className="text-xs font-semibold uppercase tracking-wider text-zinc-500">
                                Investigation history
                            </h2>
                            {investigations.length === 0 ? (
                                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-6 text-xs text-zinc-500">
                                    Select any error group and click <strong>Investigate with AI</strong> to generate a
                                    grounded report.
                                </div>
                            ) : (
                                <div className="space-y-2">
                                    {investigations.map((inv) => {
                                        const isSelected = selectedInvestigation?.id === inv.id;
                                        return (
                                            <button
                                                key={inv.id}
                                                type="button"
                                                onClick={() => setSelectedInvestigationId(inv.id)}
                                                className={`w-full rounded-lg border p-3 text-left transition ${
                                                    isSelected
                                                        ? 'border-zinc-600 bg-zinc-800/80'
                                                        : 'border-zinc-800 bg-zinc-900/40 hover:border-zinc-700'
                                                }`}
                                            >
                                                <div className="flex items-center justify-between gap-2">
                                                    <span className="font-mono text-[10px] uppercase text-zinc-400">
                                                        {inv.status} · {inv.model}
                                                    </span>
                                                    {inv.confidence && (
                                                        <span
                                                            className={`rounded border px-1.5 py-0.5 text-[10px] uppercase ${CONFIDENCE_BADGE[inv.confidence]}`}
                                                        >
                                                            {inv.confidence}
                                                        </span>
                                                    )}
                                                </div>
                                                <p className="mt-1 truncate font-mono text-xs text-zinc-200">
                                                    {inv.group_signature}
                                                </p>
                                                <div className="mt-1 flex items-center justify-between text-[11px] text-zinc-500">
                                                    <span>{formatTime(inv.created_at)}</span>
                                                    {inv.current_fingerprint_total > inv.occurrence_count_at_run && (
                                                        <span className="text-rose-400">
                                                            {inv.occurrence_count_at_run} →{' '}
                                                            {inv.current_fingerprint_total}×
                                                        </span>
                                                    )}
                                                </div>
                                            </button>
                                        );
                                    })}
                                </div>
                            )}
                        </aside>

                        <section className="lg:col-span-8">
                            {!selectedInvestigation ? (
                                <div className="rounded-lg border border-zinc-800 bg-zinc-900/50 p-10 text-center text-xs text-zinc-500">
                                    No investigation selected.
                                </div>
                            ) : (
                                <article className="space-y-5 rounded-lg border border-zinc-800 bg-zinc-900/50 p-6">
                                    <div className="flex flex-wrap items-start justify-between gap-3 border-b border-zinc-800 pb-4">
                                        <div>
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="rounded border border-zinc-700 bg-zinc-800 px-2 py-0.5 font-mono text-[10px] uppercase text-zinc-200">
                                                    {selectedInvestigation.status}
                                                </span>
                                                <span className="font-mono text-[11px] text-zinc-400">
                                                    {selectedInvestigation.model}
                                                </span>
                                                {selectedInvestigation.confidence && (
                                                    <span
                                                        className={`rounded border px-2 py-0.5 text-[10px] font-medium uppercase ${CONFIDENCE_BADGE[selectedInvestigation.confidence]}`}
                                                    >
                                                        {selectedInvestigation.confidence} confidence
                                                    </span>
                                                )}
                                                {selectedInvestigation.previous_investigation_count > 0 && (
                                                    <span className="text-[11px] text-amber-300">
                                                        Recurring ({selectedInvestigation.previous_investigation_count}{' '}
                                                        prior)
                                                    </span>
                                                )}
                                            </div>
                                            <h2 className="mt-2 break-words font-mono text-sm font-semibold text-zinc-100">
                                                {selectedInvestigation.group_signature}
                                            </h2>
                                            <p className="mt-1 text-[11px] text-zinc-500">
                                                Occurrences at run: {selectedInvestigation.occurrence_count_at_run} ·
                                                Total across sources: {selectedInvestigation.current_fingerprint_total}
                                            </p>
                                        </div>

                                        <button
                                            type="button"
                                            onClick={() => deleteInvestigation(selectedInvestigation.id)}
                                            className="text-xs text-zinc-500 hover:text-red-400"
                                        >
                                            Delete
                                        </button>
                                    </div>

                                    {(selectedInvestigation.status === 'pending' ||
                                        selectedInvestigation.status === 'running') && (
                                        <p className="text-xs text-emerald-300">
                                            Analyzing redacted log evidence locally with {selectedInvestigation.model}…
                                            This page refreshes automatically.
                                        </p>
                                    )}

                                    {selectedInvestigation.status === 'failed' && (
                                        <div className="rounded-md border border-red-500/30 bg-red-500/10 p-4 text-xs text-red-300">
                                            {selectedInvestigation.error_message ?? 'Investigation failed.'}
                                        </div>
                                    )}

                                    {selectedInvestigation.status === 'ready' && (
                                        <div className="space-y-5 text-sm">
                                            <div>
                                                <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                    What happened
                                                </h3>
                                                <p className="mt-1.5 leading-relaxed text-zinc-200">
                                                    {selectedInvestigation.summary}
                                                </p>
                                                {selectedInvestigation.confidence_reason && (
                                                    <p className="mt-1 text-xs text-zinc-400">
                                                        Confidence note: {selectedInvestigation.confidence_reason}
                                                    </p>
                                                )}
                                            </div>

                                            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                                <div>
                                                    <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                        Observed symptoms
                                                    </h3>
                                                    <ul className="mt-2 list-disc space-y-1 pl-4 text-xs text-zinc-300">
                                                        {selectedInvestigation.symptoms.map((item, idx) => (
                                                            <li key={idx}>{item}</li>
                                                        ))}
                                                    </ul>
                                                </div>

                                                <div>
                                                    <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                        Potential root causes (hypotheses)
                                                    </h3>
                                                    <ul className="mt-2 list-disc space-y-1 pl-4 text-xs text-zinc-300">
                                                        {selectedInvestigation.root_causes.map((item, idx) => (
                                                            <li key={idx}>{item}</li>
                                                        ))}
                                                    </ul>
                                                </div>
                                            </div>

                                            <div>
                                                <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                    Supporting log entries (
                                                    {selectedInvestigation.supporting_entries.length})
                                                </h3>
                                                {selectedInvestigation.supporting_entries.length === 0 ? (
                                                    <p className="mt-2 text-xs text-zinc-500">
                                                        The model did not reference any verifiable entry IDs.
                                                    </p>
                                                ) : (
                                                    <div className="mt-2 space-y-2">
                                                        {selectedInvestigation.supporting_entries.map((entry) => (
                                                            <div
                                                                key={entry.id}
                                                                className="rounded border border-zinc-800 bg-zinc-950 p-3 font-mono text-[11px]"
                                                            >
                                                                <div className="flex flex-wrap items-center gap-2 text-zinc-500">
                                                                    <span className="text-zinc-300">#{entry.id}</span>
                                                                    <span>line {entry.line_number}</span>
                                                                    <span>{entry.service ?? 'unknown'}</span>
                                                                    <span>{formatTime(entry.timestamp)}</span>
                                                                </div>
                                                                <p className="mt-1 break-words text-zinc-200">
                                                                    {entry.message}
                                                                </p>
                                                            </div>
                                                        ))}
                                                    </div>
                                                )}
                                            </div>

                                            <div className="grid grid-cols-1 gap-4 md:grid-cols-2">
                                                <div>
                                                    <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                        Investigate next
                                                    </h3>
                                                    <ul className="mt-2 list-decimal space-y-1 pl-4 text-xs text-zinc-300">
                                                        {selectedInvestigation.next_steps.map((item, idx) => (
                                                            <li key={idx}>{item}</li>
                                                        ))}
                                                    </ul>
                                                </div>

                                                <div>
                                                    <h3 className="text-xs font-semibold uppercase tracking-wider text-zinc-400">
                                                        Possible solutions
                                                    </h3>
                                                    <ul className="mt-2 list-disc space-y-1 pl-4 text-xs text-zinc-300">
                                                        {selectedInvestigation.possible_solutions.map((item, idx) => (
                                                            <li key={idx}>{item}</li>
                                                        ))}
                                                    </ul>
                                                </div>
                                            </div>
                                        </div>
                                    )}
                                </article>
                            )}
                        </section>
                    </div>
                )}

                {activeTab === 'settings' && (
                    <section className="max-w-2xl space-y-5 rounded-lg border border-zinc-800 bg-zinc-900/50 p-6">
                        <div>
                            <h2 className="text-sm font-semibold text-zinc-100">Local Ollama configuration</h2>
                            <p className="mt-1 text-xs text-zinc-400">
                                LogMind only permits local endpoints (`127.0.0.1`, `localhost`, `[::1]`, or
                                `host.docker.internal`). Sensitive tokens and passwords are redacted before any log
                                evidence is sent to Ollama.
                            </p>
                        </div>

                        <form onSubmit={handleSettingsSubmit} className="space-y-4">
                            <div>
                                <label htmlFor="ollama_url" className="block text-xs font-medium text-zinc-300">
                                    Ollama URL
                                </label>
                                <input
                                    id="ollama_url"
                                    type="url"
                                    value={settingsForm.data.ollama_url}
                                    onChange={(event) => settingsForm.setData('ollama_url', event.target.value)}
                                    className="mt-1 block w-full rounded-md border border-zinc-700 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 focus:border-zinc-500 focus:ring-0"
                                />
                                {settingsForm.errors.ollama_url && (
                                    <p className="mt-1 text-xs text-red-400">{settingsForm.errors.ollama_url}</p>
                                )}
                            </div>

                            <div>
                                <label htmlFor="ollama_model" className="block text-xs font-medium text-zinc-300">
                                    Model name
                                </label>
                                <input
                                    id="ollama_model"
                                    type="text"
                                    value={settingsForm.data.ollama_model}
                                    onChange={(event) => settingsForm.setData('ollama_model', event.target.value)}
                                    className="mt-1 block w-full rounded-md border border-zinc-700 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 focus:border-zinc-500 focus:ring-0"
                                />
                                {settingsForm.errors.ollama_model && (
                                    <p className="mt-1 text-xs text-red-400">{settingsForm.errors.ollama_model}</p>
                                )}
                            </div>

                            <div className="flex flex-wrap items-center gap-3">
                                <button
                                    type="submit"
                                    disabled={settingsForm.processing}
                                    className="rounded-md bg-zinc-100 px-4 py-2 text-xs font-semibold text-zinc-950 hover:bg-white disabled:opacity-50"
                                >
                                    {settingsForm.processing ? 'Saving...' : 'Save settings'}
                                </button>
                                <button
                                    type="button"
                                    onClick={() => void checkOllama()}
                                    disabled={checkingOllama}
                                    className="rounded-md border border-zinc-700 px-4 py-2 text-xs font-medium text-zinc-200 hover:border-zinc-500"
                                >
                                    {checkingOllama ? 'Checking...' : 'Check connection'}
                                </button>
                            </div>
                        </form>

                        {ollamaStatus && (
                            <div
                                className={`rounded-md border p-4 text-xs ${
                                    ollamaStatus.connected
                                        ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-200'
                                        : 'border-red-500/30 bg-red-500/10 text-red-300'
                                }`}
                            >
                                <div className="font-semibold">
                                    {ollamaStatus.connected ? 'Connected to Ollama' : 'Connection failed'}
                                </div>
                                {ollamaStatus.error && <p className="mt-1">{ollamaStatus.error}</p>}
                                {ollamaStatus.models.length > 0 && (
                                    <div className="mt-3">
                                        <div className="mb-1.5 text-[11px] text-zinc-300">
                                            Available local models (click to select):
                                        </div>
                                        <div className="flex flex-wrap gap-2">
                                            {ollamaStatus.models.map((modelName) => (
                                                <button
                                                    key={modelName}
                                                    type="button"
                                                    onClick={() => settingsForm.setData('ollama_model', modelName)}
                                                    className={`rounded border px-2 py-1 font-mono text-[11px] ${
                                                        settingsForm.data.ollama_model === modelName
                                                            ? 'border-emerald-400 bg-emerald-500/20 text-white'
                                                            : 'border-zinc-700 bg-zinc-900 text-zinc-200 hover:border-zinc-500'
                                                    }`}
                                                >
                                                    {modelName}
                                                </button>
                                            ))}
                                        </div>
                                    </div>
                                )}
                            </div>
                        )}
                    </section>
                )}
            </main>
        </div>
    );
}
