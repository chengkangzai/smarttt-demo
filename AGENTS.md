# Smart TT and Ashween Travel

One code base for two travel sites on Laravel for Rust: server-rendered MiniJinja views, Tailwind 4 and TypeScript built with Vite, MySQL and a Halogen admin panel.
Ashween Travel is a real agency's live site. Smart TT is a made-up agency and a public demo. Every merge to `main` deploys both.

**This repository is public.** Never commit Ashween's tours, photos, PDFs, contact details or customers' feedback, nor any secret.
**Read `SPEC.md` first.** It describes what the app does. There is no React or Inertia in the public site.

## Documentation

Read the shipped docs for the exact installed versions. Never guess an API.

- Laravel Rust: `~/.cargo/registry/src/*/laravel-rust-0.7.0/docs/*.md` (run `cargo fetch` first). Start with the `writing-laravel-rust-apps` skill.
- Halogen has no docs in its crate. Use the tag that matches: `git clone --depth 1 -b v0.8.0 https://github.com/halogenhq/halogen /tmp/halogen`,
  then `docs/**/*.md` and the example app in `rust/examples/shop`.

## Project layout

- `src/app.rs`: application configuration, migrations, auth, routing and middleware.
- `src/routes/web.rs`, `src/http/handlers/`, `src/models/`, `src/config/`.
- `resources/views/`: pages. `resources/css/app.css`, `resources/js/app.ts`: assets.
- `database/migrations/`, `database/demo/`: schema, and the demo's sample content with its photos and itineraries.
- `src/demo/`: demo mode (`DEMO_MODE`): sign-in, limits, notices and reset. `src/http/look.rs` picks the demo's templates or Ashween's.
- `tests/`: feature tests (`#[laravel::test]`). `tests/visual/`: screenshot comparison of Ashween's look with the sample content.

## Commands

- **Before you say you are done: `bin/check`.** It runs every check CI runs, with the same settings, and a pre-push hook runs it too.
  CI calls the same file, so a new check goes there and nowhere else. Never push with `--no-verify`.
- Tests: `cargo test` (one file: `cargo test --test home`). They need MySQL 8.4; set `DATABASE_URL` in `.env`.
- Lint and format: `cargo clippy --all-targets -- -D warnings`, `cargo fmt`
- Frontend: `npm run build`, `npm run types:check`, `npm run check` / `npm run check:fix`
- App commands: `cargo run -- <command>`, such as `cargo run -- migrate`

## Test first

Commit a failing test, then the code that makes it pass, as two commits. Never weaken, skip or delete a test to get green.

## Conventions

- Check the installed framework docs first. Never guess Laravel for Rust APIs from Laravel PHP or other Rust frameworks—use the `writing-laravel-rust-apps` skill to locate and read the exact Markdown docs for the installed `laravel-rust` version.
- Check sibling files before adding new code and match the application's existing patterns. Be disciplined about creating new folders—organize cleanly by domain, keep a model's factory and policy in the same file as the model, and group small sets of events or listeners together rather than splitting every type into its own file.
- Keep handlers lean and resource-oriented, using standard CRUD actions (`index`, `show`, `create`, `store`, `edit`, `update`, `destroy`). When an operation doesn't fit those verbs, create a focused sub-resource handler module rather than adding custom verb functions to an existing resource.
- Write expressive, direct, idiomatic Rust. Favor clear domain names, short cohesive functions, and shallow structure over layers of indirection (no speculative repositories or abstract wrappers). Use comments sparingly—only for a non-obvious *why*, never to narrate what the code does.
- Keep tests straightforward and focused on app behavior. Write HTTP feature tests (`app.get`, `app.post`, etc.) with subsystem fakes (`queue::fake`, `mail::fake`, etc.), and test jobs, listeners, and scheduled logic directly in their own test files. Verify changes with real tests rather than throwaway scripts, and do not test framework behavior itself.

## Skills

Load the relevant skill under `.agents/skills/` when working on these areas:

- `writing-laravel-rust-apps` — Locating version-matched framework docs, application structure, resource handlers, action functions, and Rust style.
- `database-and-models` — Models, typed queries, relationships, forward-only migrations, schema builder, and factories.
- `validation-and-input` — Typed request bodies (`Valid<T>`), query structs (`Query<T>`), authorization hooks, and custom rules.
- `auth-and-authorization` — Session/request authentication, two-factor authentication, personal access tokens, password confirmation, auth pages, `#[policy]` structs, and permission checks.
- `testing-laravel-rust-apps` — Writing feature tests, database/factory/seeder setup, faking subsystems, and testing jobs and scheduled code directly.
- `upgrading-laravel-rust` — Upgrading `laravel-rust` to the latest release and applying applicable changes from the bundled `docs/upgrade.md`.
