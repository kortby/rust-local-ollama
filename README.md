# Inkling

A local-first, full-stack Rust + React web application for experimenting with practical, non-cloud workflows powered by **Ollama** (`inkling-2-mini` by default). All inference runs locally against your own Ollama server—no external LLM APIs or cloud services.

## Tech Stack

- **Backend:** [Laravel for Rust](https://laravel.com/rust/docs) `0.4` (Rust 2024 edition, `tokio`, `serde`, `serde_json`, `thiserror`, `tracing`, `mimalloc`)
- **Authentication:** `laravel-rust-breeze` session auth, CSRF protection (`PreventRequestForgery` + `XSRF-TOKEN` cookie), and model policies
- **Database:** PostgreSQL (`database-postgres` feature) with forward-only compiled Rust migrations
- **Queues & Storage:** Database-backed background jobs (`queue:work`) and local filesystem storage with chunked streaming (`storage::read_stream`)
- **Frontend:** Inertia v3 (`@inertiajs/react`), React 19, TypeScript, Tailwind CSS v4, and Vite Plus (`vp`)
- **AI Runtime:** Local [Ollama](https://ollama.com/) HTTP API (`/api/chat` with structured JSON schema `format` outputs, and `/api/tags` for model discovery)

## High-Level Architecture

```text
Browser (React + Inertia v3 + Tailwind v4)
   │
   ├── Inertia page visits / forms (CSRF via XSRF-TOKEN cookie)
   └── JSON fetch requests (/chat, /studio/*, /logmind/ollama/status)
            │
            ▼
   Laravel for Rust (src/routes/web.rs + Authenticate middleware)
     ├── Synchronous handlers ──► Ollama HTTP client (src/services/ollama.rs)
     │                              └── http://127.0.0.1:11434/api/chat & /api/tags
     ├── PostgreSQL models & queries (src/models/)
     ├── Local file storage (storage/app/logmind/)
     └── Database queue jobs (src/jobs/)
            ├── OrganizeInkling        (Vault background triage)
            ├── IngestLogFile          (LogMind streaming parser + correlator)
            └── RunLogInvestigation    (LogMind redacted AI investigation)
```

## Features & Modules

### 1. Local Chat (`/dashboard`)
Multi-turn conversation interface backed by `POST /chat`.
- Sends the full validated conversation history (`user`/`assistant` roles only—`system` role injection is rejected by `StoreChat` validation) to Ollama `/api/chat`.
- Returns `{ reply, model }` JSON with explicit `502`/`504` error handling (`OllamaError`) when Ollama is unreachable, times out, or returns invalid output.
- Uses the `X-XSRF-TOKEN` header read from the `XSRF-TOKEN` cookie for CSRF-safe `fetch` POST requests.

### 2. Inkling Vault (`/vault`)
Zero-friction note capture where raw text is persisted immediately and organized asynchronously in the background.
- `POST /vault` stores the raw note (`status: pending`) and dispatches `OrganizeInkling`.
- `OrganizeInkling` calls `ollama::organize` with a strict JSON schema (`format`, `temperature: 0.2`) to extract:
  - `title`, 1-sentence `summary`, `kind` (`idea`, `task`, `meeting`, `reference`, `decision`, `journal`)
  - normalized/deduplicated `tags` and `entities`
  - concrete `action_items` with optional `due_hint`
- Computes related notes deterministically from overlapping `tags`/`entities`—no vector database required.
- UI uses Inertia `usePoll` (2.5s interval) **only** while notes are `pending` or `processing`, stopping automatically once idle.

### 3. Writing & Diff Studio (`/studio`)
Distraction-free draft editor with surgical rewrites, word-level diffs, and structured critique.
- **Rewrites (`POST /studio/rewrites`):** Supports `tighten`, `clearer`, `friendlier`, `direct`, `bulletize`, `fix_grammar`, `tldr`, and `custom` instructions. Strips accidental markdown fences or surrounding quotes from model output.
- **Word-level diff:** Pure client-side LCS token diff in `resources/js/pages/Studio.tsx` with Inline, Side-by-side, and Clean views, selection-only replacement, and a 20-step Undo stack.
- **Critique (`POST /studio/critiques`):** Uses Ollama JSON schema output to return `readability`, `tone`, and up to 5 grounded edit suggestions with one-click Apply.

### 4. LogMind — Local AI Log Investigator (`/logmind`)
A dark-themed developer tool for analyzing application and infrastructure logs. Deterministic analysis runs first; Ollama is only invoked when you explicitly request an investigation.
- **Streaming ingestion (`POST /logmind/sources` → `IngestLogFile`):**
  - Accepts `.log`, `.txt`, `.json`, `.jsonl`, `.ndjson`, and `.csv` up to **100 MB** (`LimitUploads::megabytes(100)`).
  - Stored under a randomly generated path (client filenames are sanitized for display only and never used as filesystem paths).
  - Streams bytes incrementally with `storage::read_stream`, caps single lines at 16 KiB, handles malformed/truncated lines and invalid UTF-8 safely, and batch-inserts rows (`200` per SQL insert) while updating `bytes_processed`/`total_lines` for live progress bars.
- **Deterministic parsing, grouping & correlation (`src/services/log_parser.rs`):**
  - Parses structured JSON logs and common plain-text log formats (timestamps, severities, `[service]`/`service=`, `trace_id`, `request_id`).
  - Normalizes variable tokens (UUIDs, IPv4 addresses, timestamps, hex IDs, numbers/durations, `key=val` variables) and hashes `(severity, service, signature)` with deterministic FNV-1a 64-bit fingerprints.
  - Detects spikes when a minute bucket is `>= 3` and `>= 2.5×` the group's average across `>= 2` buckets.
  - Correlates groups via shared `trace_id`/`request_id` or overlapping 120s time windows across services (explicitly labeled as **correlation, not confirmed causation**).
- **AI Investigation (`POST /logmind/groups/{error_group}/investigations` → `RunLogInvestigation`):**
  - Redacts secrets before inference via `src/services/log_redactor.rs` (URL credentials, `Bearer` tokens, `AKIA...`/`sk-...`/`ghp_...`/JWTs, and sensitive `key=value` / JSON fields).
  - Wraps all log lines inside `<untrusted_logs>...</untrusted_logs>` delimiters (escaping closing tags) with system instructions to treat logs strictly as passive data.
  - Uses strict JSON schema output and **post-validates `supporting_entry_ids` in Rust** against the actual entry IDs sent to Ollama so hallucinated evidence IDs cannot be persisted.
  - Saves full investigation history and tracks fingerprint occurrence counts across runs.
- **Local-only settings (`GET /logmind/ollama/status`, `PATCH /logmind/settings`):**
  - Restricts configured Ollama URLs to loopback/local hosts (`127.0.0.1`, `localhost`, `[::1]`, `::1`, `host.docker.internal`).
  - Queries `/api/tags` to check connection status and list available local models.

## Routes

All application routes below require authentication (`Authenticate` middleware in `src/routes/web.rs`):

| Method | Path | Handler | Purpose |
| --- | --- | --- | --- |
| `GET` | `/dashboard` | `dashboard::show` | Local chat page |
| `POST` | `/chat` | `chat::store` | Send multi-turn chat to Ollama |
| `GET` | `/vault` | `inklings::index` | Inkling Vault with filters & related links |
| `POST` | `/vault` | `inklings::store` | Save note and queue `OrganizeInkling` |
| `DELETE` | `/vault/{inkling}` | `inklings::destroy` | Delete note (owner policy) |
| `POST` | `/vault/{inkling}/organize` | `inkling_organizations::store` | Retry or re-organize note |
| `PATCH` | `/action-items/{action_item}` | `action_items::update` | Toggle extracted task completion |
| `DELETE` | `/action-items/{action_item}` | `action_items::destroy` | Delete extracted task |
| `GET` | `/studio` | `studio::show` | Writing & Diff Studio |
| `POST` | `/studio/rewrites` | `studio_rewrites::store` | Rewrite draft or selection |
| `POST` | `/studio/critiques` | `studio_critiques::store` | Structured critique suggestions |
| `GET` | `/logmind` | `logmind::show` | LogMind workspace |
| `POST` | `/logmind/sources` | `log_sources::store` | Upload log file & queue `IngestLogFile` |
| `DELETE` | `/logmind/sources/{log_source}` | `log_sources::destroy` | Delete source & stored file |
| `POST` | `/logmind/groups/{error_group}/investigations` | `log_investigations::store` | Queue `RunLogInvestigation` |
| `DELETE` | `/logmind/investigations/{log_investigation}` | `log_investigations::destroy` | Delete saved investigation |
| `GET` | `/logmind/ollama/status` | `logmind_settings::status` | Check Ollama `/api/tags` |
| `PATCH` | `/logmind/settings` | `logmind_settings::update` | Save per-user local Ollama URL/model |

## Database Schema

Migrations live in `database/migrations/` and are compiled directly into the binary via `laravel::db::migrations!`:

- **Framework tables:** `users`, `sessions`, `cache`, `jobs`
- **Vault:** `inklings`, `action_items`
- **LogMind:** `log_sources`, `error_groups`, `log_entries`, `log_investigations`, `logmind_settings`

## Project Layout

```text
src/
├── app.rs                  # App configuration, migrations, auth, routing, middleware
├── config/services.rs      # Ollama config section (OLLAMA_URL, OLLAMA_MODEL, OLLAMA_TIMEOUT)
├── http/handlers/          # Lean resource-oriented HTTP & Inertia handlers
├── jobs/                   # Background queue jobs (OrganizeInkling, IngestLogFile, RunLogInvestigation)
├── models/                 # Models, enums, authorization policies, and factories
├── routes/                 # web.rs, api.rs, channels.rs, auth.rs
└── services/               # ollama.rs, log_parser.rs, log_redactor.rs
database/migrations/        # Forward-only Rust migrations
resources/js/pages/         # Dashboard.tsx, Vault.tsx, Studio.tsx, LogMind.tsx, auth/profile pages
tests/                      # Feature, job, and pure unit tests (#[laravel::test])
```

## Configuration

Configured in `src/config/services.rs` with defaults:

| Variable | Default | Description |
| --- | --- | --- |
| `OLLAMA_URL` | `http://127.0.0.1:11434` | Local Ollama server base URL |
| `OLLAMA_MODEL` | `inkling-2-mini` | Default model used by Chat, Vault, Studio, and LogMind |
| `OLLAMA_TIMEOUT` | `120` | Request timeout in seconds |
| `QUEUE_CONNECTION` | `database` (in `.env.example`) | Queue backend (`sync` runs jobs inline; tests default to `sync`) |
| `DATABASE_URL` | `postgres://postgres@127.0.0.1/laravel` | PostgreSQL connection string |

## Local Development

### Prerequisites
- Rust (toolchain matching `Cargo.toml`: `edition = "2024"`, `rust-version = "1.99"`)
- Node.js `>= 22.18` and npm
- PostgreSQL
- Ollama running locally with your model pulled:
  ```sh
  ollama list
  ollama pull inkling-2-mini
  ```

### Setup & Run
```sh
cp .env.example .env
npm install
cargo run -- migrate
npm run dev
```

`npm run dev` runs three processes concurrently:
1. `dev:server` — Rust web server (`cargo run` with `nodemon` auto-restart)
2. `dev:queue` — Background worker (`cargo run --quiet -- queue:work`) required for **Vault** triage and **LogMind** ingestion/investigations
3. `dev:vite` — Vite Plus dev server (`vp dev`)

## Testing & Verification

```sh
cargo test                     # Full test suite (requires Postgres running locally)
cargo test --test chat         # Chat handler & Ollama error handling
cargo test --test vault        # Vault capture, OrganizeInkling job, filters & policies
cargo test --test studio       # Studio rewrites, critique filtering & validation
cargo test --test logmind      # Redactor, parser, streaming ingest, investigation & isolation
cargo clippy --all-targets     # Rust linting
npx vp fmt --check resources/js/pages/LogMind.tsx
```

Tests isolate HTTP calls with `laravel::http::client::fake()`, file storage with `laravel::storage::fake()`, and queues with `laravel::queue::fake()`, while running database tests inside rolled-back PostgreSQL transactions.

## Security Notes

- Every feature route is protected by `Authenticate`, and resource mutations enforce owner policies (`InklingPolicy`, `ActionItemPolicy`, `LogSourcePolicy`, `ErrorGroupPolicy`, `LogInvestigationPolicy`).
- LogMind never executes content from logs, sanitizes uploaded filenames, streams files incrementally from randomized storage paths, redacts credentials before AI analysis, wraps untrusted log data in explicit delimiters, and drops hallucinated entry IDs not present in the prompt.
- Per-user Ollama settings only allow loopback/local hostnames so log evidence cannot be pointed at external cloud endpoints.

## Known Repo Caveats

- `resources/views/app.html` and `tsconfig.json` target the React entrypoint (`resources/js/app.tsx`), while `vite.config.ts` currently still references `@vitejs/plugin-vue` and `resources/js/app.ts` (`@vitejs/plugin-react` is already installed in `devDependencies`).
- `@types/react` and `@types/react-dom` are not currently installed in `package.json`, so `npm run types:check` reports missing React type declarations across `.tsx` files.
- `RequireVerifiedEmail` middleware is currently commented out in `src/routes/web.rs`, so `tests/email_verification.rs::unverified_users_are_sent_to_the_verification_prompt` fails unless re-enabled.

## License

MIT — see [LICENSE.md](LICENSE.md).
