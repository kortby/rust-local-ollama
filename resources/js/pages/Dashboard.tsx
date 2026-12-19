import InputError from '@/components/InputError';
import PrimaryButton from '@/components/PrimaryButton';
import SecondaryButton from '@/components/SecondaryButton';
import AuthenticatedLayout from '@/layouts/AuthenticatedLayout';
import { Head } from '@inertiajs/react';
import { FormEvent, KeyboardEvent, useEffect, useRef, useState } from 'react';

type ChatRole = 'user' | 'assistant';

interface ChatMessage {
    role: ChatRole;
    content: string;
}

interface ChatResponse {
    reply: string;
    model: string;
}

interface ErrorResponse {
    message?: string;
    errors?: Record<string, string[]>;
}

const STARTER_PROMPTS = [
    'Summarize how Rust ownership works in 3 bullets.',
    'Help me draft a short project update.',
    'Explain the difference between async and threads.',
];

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

export default function Dashboard({ model }: { model: string }) {
    const [messages, setMessages] = useState<ChatMessage[]>([]);
    const [input, setInput] = useState('');
    const [isSending, setIsSending] = useState(false);
    const [error, setError] = useState<string | null>(null);
    const messagesEndRef = useRef<HTMLDivElement>(null);
    const textareaRef = useRef<HTMLTextAreaElement>(null);

    useEffect(() => {
        messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' });
    }, [messages, isSending]);

    const sendMessage = async (rawContent: string) => {
        const content = rawContent.trim();

        if (!content || isSending) {
            return;
        }

        const nextMessages: ChatMessage[] = [...messages, { role: 'user', content }];

        setMessages(nextMessages);
        setInput('');
        setError(null);
        setIsSending(true);

        try {
            const headers: Record<string, string> = {
                'Content-Type': 'application/json',
                Accept: 'application/json',
            };
            const xsrfToken = getCookie('XSRF-TOKEN');

            if (xsrfToken) {
                headers['X-XSRF-TOKEN'] = xsrfToken;
            }

            const response = await fetch('/chat', {
                method: 'POST',
                headers,
                body: JSON.stringify({ messages: nextMessages }),
            });

            const payload = (await response.json().catch(() => null)) as ChatResponse | ErrorResponse | null;

            if (!response.ok) {
                setMessages(messages);
                setInput(content);
                setError(getErrorMessage(payload as ErrorResponse | null, response.status));
                return;
            }

            const reply = (payload as ChatResponse)?.reply ?? '';

            setMessages([...nextMessages, { role: 'assistant', content: reply }]);
        } catch {
            setMessages(messages);
            setInput(content);
            setError('Could not connect to the server. Please try again.');
        } finally {
            setIsSending(false);
            textareaRef.current?.focus();
        }
    };

    const handleSubmit = (event: FormEvent<HTMLFormElement>) => {
        event.preventDefault();
        void sendMessage(input);
    };

    const handleKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
        if (event.key === 'Enter' && !event.shiftKey) {
            event.preventDefault();
            void sendMessage(input);
        }
    };

    const handleClear = () => {
        setMessages([]);
        setError(null);
        setInput('');
        textareaRef.current?.focus();
    };

    return (
        <AuthenticatedLayout
            header={
                <div className="flex items-center justify-between gap-4">
                    <div className="flex items-center gap-3">
                        <h2 className="text-xl font-semibold leading-tight text-gray-800">Dashboard</h2>
                        <span className="inline-flex items-center rounded-full bg-gray-100 px-2.5 py-0.5 text-xs font-medium text-gray-700">
                            {model}
                        </span>
                    </div>

                    {messages.length > 0 && (
                        <SecondaryButton type="button" onClick={handleClear} disabled={isSending}>
                            New chat
                        </SecondaryButton>
                    )}
                </div>
            }
        >
            <Head title="Dashboard" />

            <div className="py-8">
                <div className="mx-auto max-w-4xl sm:px-6 lg:px-8">
                    <div className="flex h-[calc(100vh-14rem)] min-h-[28rem] flex-col overflow-hidden bg-white shadow-sm sm:rounded-lg">
                        <div className="flex-1 overflow-y-auto p-6">
                            {messages.length === 0 ? (
                                <div className="flex h-full flex-col items-center justify-center text-center">
                                    <h3 className="text-lg font-semibold text-gray-900">Chat with {model}</h3>
                                    <p className="mt-1 max-w-md text-sm text-gray-500">
                                        Send a message to your local Ollama model. Conversation history stays in this
                                        tab.
                                    </p>

                                    <div className="mt-6 flex flex-wrap justify-center gap-2">
                                        {STARTER_PROMPTS.map((prompt) => (
                                            <button
                                                key={prompt}
                                                type="button"
                                                onClick={() => void sendMessage(prompt)}
                                                className="rounded-lg border border-gray-200 bg-gray-50 px-3 py-2 text-left text-xs text-gray-700 transition hover:border-gray-300 hover:bg-gray-100"
                                            >
                                                {prompt}
                                            </button>
                                        ))}
                                    </div>
                                </div>
                            ) : (
                                <div className="flex flex-col gap-4">
                                    {messages.map((message, index) => (
                                        <div
                                            key={index}
                                            className={`flex ${message.role === 'user' ? 'justify-end' : 'justify-start'}`}
                                        >
                                            <div
                                                className={`max-w-[80%] rounded-2xl px-4 py-3 text-sm leading-relaxed ${
                                                    message.role === 'user'
                                                        ? 'bg-gray-800 text-white'
                                                        : 'bg-gray-100 text-gray-900'
                                                }`}
                                            >
                                                {message.role === 'assistant' && (
                                                    <div className="mb-1 text-xs font-medium text-gray-500">
                                                        {model}
                                                    </div>
                                                )}
                                                <div className="whitespace-pre-wrap break-words">{message.content}</div>
                                            </div>
                                        </div>
                                    ))}

                                    {isSending && (
                                        <div className="flex justify-start">
                                            <div className="rounded-2xl bg-gray-100 px-4 py-3 text-sm text-gray-500">
                                                <div className="mb-1 text-xs font-medium text-gray-500">{model}</div>
                                                Thinking...
                                            </div>
                                        </div>
                                    )}

                                    <div ref={messagesEndRef} />
                                </div>
                            )}
                        </div>

                        <div className="border-t border-gray-200 bg-gray-50 p-4">
                            <InputError message={error ?? undefined} className="mb-2" />

                            <form onSubmit={handleSubmit} className="flex items-end gap-3">
                                <textarea
                                    ref={textareaRef}
                                    value={input}
                                    onChange={(event) => setInput(event.target.value)}
                                    onKeyDown={handleKeyDown}
                                    placeholder={`Message ${model}...`}
                                    rows={2}
                                    disabled={isSending}
                                    className="block w-full resize-none rounded-md border-gray-300 bg-white text-sm shadow-sm focus:border-indigo-500 focus:ring-indigo-500 disabled:bg-gray-100"
                                />

                                <PrimaryButton
                                    type="submit"
                                    disabled={isSending || !input.trim()}
                                    className="shrink-0 py-2.5"
                                >
                                    {isSending ? 'Sending...' : 'Send'}
                                </PrimaryButton>
                            </form>

                            <p className="mt-2 text-xs text-gray-500">
                                Press Enter to send, Shift+Enter for a new line.
                            </p>
                        </div>
                    </div>
                </div>
            </div>
        </AuthenticatedLayout>
    );
}
