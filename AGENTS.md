# AGENTS.md — laravel-rust-ddd-boilerplate

Backend-only API boilerplate on Laravel for Rust in a modular DDD structure: auth (register, login, Google login, password reset, refresh tokens), roles and permissions, catalog, orders, and DOKU payments (Virtual Account and QRIS). Port of `laravel-ddd-boilerplate` (PHP) and `laravel-go-ddd-boilerplate` (Go).

## How to work

1. **Think before coding.** State your assumptions. If there are several interpretations, name them instead of picking one silently. Ask only when the answer cannot be found in the code; if it can be inferred, proceed.
2. **Simplicity first.** Write the minimum code that solves the request. No features, abstractions, or configuration that were not asked for. If 200 lines could be 50, rewrite it.
3. **Surgical changes.** Touch only what the task needs. Don't "improve" adjacent code, comments, or formatting. Match the existing style. If you notice unrelated dead code, mention it; don't delete it. Remove only the imports/variables your own change made unused.
4. **Goal-driven execution.** Define a check for "done": for a bug, write a test that reproduces it, then make it pass. For multi-step work, state a short plan as `step -> verify: check`. If you cannot run the tests, say so; never claim they passed.

## Code structure

- Use the framework's own tools first: typed request bodies with `#[laravel::input]` and `#[validate(...)]` (`Valid<T>`, `Query<T>`), `require_permission` (authorization), models and typed queries (data access), `#[derive(Section)]` settings. Don't build replacement layers; there is no repository layer, so don't add one.
- Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks: read the docs of the installed version (`~/.cargo/registry/src/*/laravel-rust-0.4.0/docs/*.md`, see the `writing-laravel-rust-apps` skill).
- Each business area is a module in `src/modules/<module>/` (`auth`, `catalog`, `order`, `payment`):
  - the root `mod.rs` (and files it declares privately, such as `catalog/stock.rs`) is the module's public surface: permissions, messages, and the functions other modules may call, implemented right there (no wrappers around `domain`).
  - `domain/` — models with their factories, statuses, domain errors and rules. No HTTP and no infrastructure.
  - `application/` — use cases (one function each, e.g. `place_order`, `expire_orders`), settings, message handlers (`messages.rs` with the module's `subscribe`) and mail.
  - `client`, `backoffice`, `webhooks` — handlers, request bodies, resources and `routes` per channel (a file, or a folder with `forms.rs`, `handlers.rs`, `resources.rs` when it grows). Channels don't share code.
  - `console.rs` — the module's commands and its `schedule` function.
  - adapters for external services (`auth/google.rs`, `payment/doku/`). There is one gateway, so `Doku` is a concrete type that speaks the domain's types (`VirtualAccountRequest`, `Instruction`); add a trait only when a second gateway arrives.
- Another module is used only through its root (`crate::modules::<other>::Item`), never its submodules. Calls between modules run one way with no cycle (payment → order → catalog, auth): a module calls the roots of the modules it depends on and hears back only through their messages (e.g. Catalog handles `order::OrderExpired`). The one exception is the role table in `auth/domain/role.rs`, which reads each module's `PERMISSION*` constants from its root. `src/shared/` (`api`, `activity`, `actor`, `messaging`, `public_id`, `smtp2go`) is the shared kernel every module may use; it names no module. `tests/architecture.rs` enforces these rules. Fix the code, not the rule.
- Modules must stay movable to their own service in another language (the PHP and Go ports): what a root shows (function signatures, fields, re-exports, messages) is plain data (strings, numbers, bools, public ids, times), never a model; and no transaction spans two modules: never call another module inside your `db::transaction`.
- Messages between modules go through the outbox (`shared::messaging`): a message is a `Serialize`/`Deserialize` struct in the producer's root that implements `Message` with a versioned `NAME` (`order.paid.v1`) and a JSON payload of public ids and plain values; record it with `messaging::record` inside the transaction that makes the change (it fails outside one). A handler is an `async fn(TheMessage) -> laravel::Result<()>` in `application/messages.rs`, subscribed in the module's `subscribe` (called from `src/app.rs`) with a stable consumer name `<module>.<action>` (e.g. `order.mark-paid`, the same in the PHP and Go ports). Handlers run from the queue at least once and are skipped on a repeat (`processed_messages`). A breaking payload change gets a new name (`.v2`), not a new shape.
- Wiring is explicit and lives outside the modules: routes in `src/routes/api.rs` (under `/api`: `/v1`, `/backoffice/v1` with the `backoffice.access` permission, `/webhooks`), the schedule and app-wide commands in `src/console/mod.rs` (calling each module's `schedule`), message subscriptions (calling each module's `application::subscribe`), mailers, middleware and the error renderer in `src/app.rs`. Commands, listeners and settings sections register themselves through their attributes.
- API versions live only in the URL prefix, not in folders; don't add `v1` modules. Only a breaking change gets a new version: a `v2` module beside the channel with only the changed handlers, mounted under `/api/v2`; the domain and application layers are not copied.
- Put logic in `application/` only when it is a real use case or is used in 2+ places; a plain read stays in the handler.
- Settings are `#[derive(Section)]` structs with `#[env(...)]` fields in the module that owns them, read with the `Section<T>` extractor or `laravel::config().section::<T>()`.
- Migrations and seeders stay in `database/` (not in modules); factories live next to their model.
- Follow the patterns already present in the area you are changing. Don't create new base folders or add dependencies without approval.

## API responses

- Every response uses the envelope `{code, success, message, data?, meta?, server_time}` from `shared::api`. Lists use `api::paginated` (`meta`: `current_page`, `last_page`, `per_page`, `total`; `page`/`per_page` 1–100, default 15). Creates answer 201.
- Errors are rendered once in `shared::api::render_error`: validation errors go under `data`; other errors answer the generic text of their status. To show the client a specific message, return a validation error (`invalid!`) or `api::fail(status, message)`. Domain errors that need a status are typed errors wrapped with it (`laravel::Error::new(422, ProductUnavailable)`), so callers can still `downcast_ref` them.
- DOKU webhooks are the exception: they answer in DOKU's own format and read the raw body to check the signature.
- Messages are Indonesian literals; every client-facing text and validation message is Indonesian. The framework words rule messages in English, so `shared/api/lang.rs` translates them in the renderer; give every field an Indonesian `label`.
- There is no input-normalizing middleware (unlike Go): route parameters are typed (`Params<Ulid>`, model binding by `public_id`) and typed query/body structs read text booleans (`?is_active=1`).
- Middleware: security headers, trusted hosts (`APP_TRUSTED_HOSTS`) and CORS (`CORS_ALLOWED_ORIGINS`) from `shared::api`. The signed-in user's id comes from `shared::actor`, which the auth guard sets. Client and backoffice channels require the `X-Api-Key` header (`API_KEY`); webhooks don't. `/up` skips them.
- Signed-in routes use the auth module's `AccessTokens` guard (access tokens only; refresh tokens work only on `/auth/refresh` through `RefreshTokens`).
- A `POST` that creates money-related records (orders, payments) uses `api::idempotency`: the same `Idempotency-Key` with the same body replays the stored response with `Idempotent-Replayed: true`.
- IDs: a model the API shows has a lowercase ULID `public_id`. Routes, request fields and resources use only `public_id` (output as `id`); the numeric `id` stays internal. A reference to another module's record stores that record's public id next to the foreign key on create (e.g. `order_items.product_public_id`), so no module reads another module's tables to show it.

## This project

- Laravel for Rust v0.4.0 (crate `laravel-rust`, imported as `laravel`; the library is `app`), Rust 1.99+. SQLite locally (`DATABASE_URL=sqlite://storage/app/database.sqlite?mode=rwc`), MySQL in production (features `database-mysql`, `database-sqlite`, `redis`, `s3`, `sqs`); tests use in-memory SQLite from `app::testing`.
- Tests: `cargo test` (narrow with `cargo test --test orders`) · Lint: `cargo clippy --all-targets -- -D warnings` · Format: `cargo fmt` · App commands: `cargo run -- <command>` (e.g. `cargo run -- route:list`, `cargo run -- migrate`).
- Roles and permissions live in `modules/auth/domain`; `auth:sync-roles` writes them to the database and runs on every deploy (the Docker `web` entrypoint runs it after `migrate`) and in the seeder. The super admin holds every permission like an admin; only it may grant or remove the super admin role.
- Background work: the queue delivers module messages and sends mail (`order.paid.v1` → payment-success email) and the scheduler runs `messages:relay` (every minute, messages a commit could not hand over), `orders:expire` (every minute; `order.expired.v1` makes Catalog release the stock and Payment expire the payments), `payments:check-pending` (every 5 minutes, asks DOKU) and the daily `auth:prune-tokens`, `activity:prune` and `messages:prune` (outbox and processed messages after 30 days). Both must run in production.
- Catalog changes and role changes are recorded in the activity log (`shared/activity.rs`). Mail can go through SMTP2GO (`MAIL_MAILER=smtp2go`, `SMTP2GO_API_KEY`; HTTP API transport in `shared/smtp2go.rs`); files through S3 (`FILESYSTEM_DISK=s3`).
- DOKU private keys may be PKCS#1, PKCS#8 or encrypted PKCS#8 PEM (`DOKU_PRIVATE_KEY_PASSPHRASE`). Legacy encrypted PEM (`Proc-Type: 4,ENCRYPTED`) is not supported; convert it with `openssl pkcs8 -topk8`.
- `.env.example`: the framework's own keys stay at the top as they ship; every key this project adds goes below them in a `# ===` section per category.
- Docker: one image (`Dockerfile`, `docker/`) runs `web`, `worker` or `scheduler` via `docker/entrypoint.sh`; `docker-compose.yml` starts all three. Only `web` migrates (`RUN_MIGRATIONS`).
- Database (production-safe): store enum values in string columns as a `#[derive(Enum)]` Rust enum, never a database enum; index every column a list or job filters or sorts on; add foreign keys for every relation. Money is whole rupiah in big integers (`i64`). Calendar spans (days) go on zoned time (`laravel::now() - 1.day()`), not on a `Timestamp`.
- Rust: expressive, direct and idiomatic; short cohesive functions; comments only for a non-obvious *why*.
- Tests: HTTP feature tests in `tests/` with factories (and their states) and subsystem fakes (`mail::fake`, `client::fake().prevent_stray_requests()`); test listeners and commands directly. Don't delete tests without approval.

## Skills

Load the relevant skill under `.agents/skills/` before working in that area: `writing-laravel-rust-apps`, `database-and-models`, `validation-and-input`, `auth-and-authorization`, `queues-and-workflows`, `testing-laravel-rust-apps`, `upgrading-laravel-rust`.

## Commits

- Conventional Commits; the summary and body are in Indonesian, the type and scope stay as below: `type(scope): ringkasan`. Types: `feat`, `fix`, `refactor`, `perf`, `test`, `docs`, `chore`, `build`, `ci`. The scope names the feature or area: a module (`auth`, `catalog`, `order`, `payment`) or a shared area (`shared`, `mail`, `console`, `docker`, `env`, `deps`).
- Summary as a short imperative phrase (`tambah`, `perbaiki`, `ubah`), lower case, no trailing period, at most ~72 characters, e.g. `feat(payment): tambah cek status pembayaran ke DOKU`.
- A body after a blank line explains why and what changes in behaviour (not a file list); wrap at ~100 characters. Only a trivial change (typo, formatting) may skip it. A breaking API change adds `BREAKING CHANGE: ...` in the footer.
- One commit per logical change; tests, migrations and docs for that change go in the same commit.
- Commit only when asked; never commit `.env`, keys or other secrets.
- No `Co-Authored-By` or other AI attribution trailers; the owner is the only author.

## Presentation PDFs

- Put presentation PDFs in `docs/presentations/`, never in `prd/`, `assets/`, or the repo root.
- File name: `<topic>-<YYYY-MM-DD>.pdf`, topic in lowercase kebab-case in the document's language (e.g. `alur-bisnis-progres-fitur-2026-12-07.pdf`). The date is when the content was current, not the export date.
- A new edition of the same topic replaces the old file (git history keeps old editions). Update its link in `docs/README.md` (or in `docs/presentations/README.md` when the repo keeps that index, linked from `docs/README.md`) in the same commit.
