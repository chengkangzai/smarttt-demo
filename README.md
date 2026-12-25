# Smart TT

Smart TT is a made-up travel agency: a small public site with an admin panel, written to try out
[Laravel for Rust](https://crates.io/crates/laravel-rust) and [Halogen](https://crates.io/crates/halogen). It is a learning project and a
demo. No real booking or payment happens, and the tours, people and prices are invented.

Live demo: https://smarttt.chengkangzai.com

## What it shows

- Public pages in English, Malay and Chinese: next departures, tour search, tour pages with itinerary PDFs, and a feedback form.
- An admin panel for tours, departures with prices and flights, bookings, payments, feedback, users and site settings.
- Four roles (Super Admin, Manager, Staff, Customer) with one permission table, and a history of every change.
- Bookings that count seats, take prices from the database and record deposits and balances without ever storing a card number.
- Invoice and receipt PDFs made on request.
- A demo mode with sign-in buttons, limits and a monthly reset. [`SPEC.md`](SPEC.md) describes all of it.

## Run it locally

You need Rust 1.99+, Node 24 and MySQL 8.4.

```shell
cp .env.example .env         # set DATABASE_URL to an empty database; set DEMO_MODE=true for the sample content
npm install && npm run build
cargo run -- key:generate
cargo run -- migrate
cargo run -- demo:reset      # loads the sample content (needs DEMO_MODE=true)
cargo run                    # http://localhost:8000, the panel is at /admin
```

With `DEMO_MODE=true` the login page has a button for each role. Without it the site is empty and the panel has Halogen's own login: make
an account with `cargo run -- user:make-admin --name "Your Name" --email you@example.com`.

## Checks

```shell
bin/check
```

It runs what CI runs: TypeScript types, frontend lint and format, the asset build, `cargo fmt --check`, clippy and `cargo test`. The tests
need MySQL; they use the database in `DATABASE_URL`.

## How the code is laid out

- `src/app.rs`, `src/routes/`, `src/http/`: application setup, routes, public pages and middleware.
- `src/models/`: models, policies, money and the permission table (`role.rs`).
- `src/admin/`: the Halogen panel, with one file for each resource.
- `src/demo/`: demo mode, its sign-in, limits, notice, reset and sample-content import.
- `src/pdf/`: invoices and receipts. `src/mail.rs`: the SMTP transport.
- `resources/views/`, `resources/css/`, `resources/js/`: templates, stylesheet and TypeScript.
- `database/migrations/`, `database/demo/`: the schema, and the sample content with its photos and itineraries.
- `tests/`: feature tests that run against MySQL.

## Credits

Photos are CC0, from rawpixel, StockSnap and the WordPress photo directory; each one is listed in
[`database/demo/SOURCES.md`](database/demo/SOURCES.md). The fonts are Overpass (SIL Open Font Licence, through `@fontsource-variable/overpass`)
and Noto Sans SC (SIL Open Font Licence, in `resources/fonts`, used in the PDFs).

## Licence

MIT, see [`LICENSE.md`](LICENSE.md).
