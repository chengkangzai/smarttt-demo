# Smart TT

Smart TT is a made-up travel agency: a small public site with an admin panel, written to try out
[Laravel for Rust](https://crates.io/crates/laravel-rust) and [Halogen](https://crates.io/crates/halogen). It is a learning project and a
demo. No real booking or payment happens, and the tours, people and prices are invented.

Live demo: https://smarttt.chengkangzai.com

## Two sites from one code base

The same code runs the demo and the website of a real agency, [Ashween Travel](https://ashween-travel.com). Two switches in `.env` tell them apart,
and both are off unless set:

| Switch | Turns on |
| --- | --- |
| `AGENCY_FEATURES` | Users and roles, packages and flights, bookings and payments, and the activity log |
| `DEMO_MODE` | The Smart TT design, demo sign-in, limits, sample content and its reset. Needs `AGENCY_FEATURES` |

Ashween sets neither. Its tours, photos and settings live in its own database and storage, not here.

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
cp .env.example .env         # set DATABASE_URL to an empty database; set AGENCY_FEATURES=true and DEMO_MODE=true for the demo
npm install && npm run build
cargo run -- key:generate
cargo run -- migrate
cargo run -- demo:reset      # loads the sample content (needs DEMO_MODE=true)
cargo run                    # http://localhost:8000, the panel is at /admin
```

With `DEMO_MODE=true` the login page has a button for each role. Without it the site has Ashween's design and no content, and the panel has
Halogen's own login: load the sample tours with `cargo run -- content:import` and make an account with `cargo run -- user:make-admin --name "Your Name" --email you@example.com`.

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
- `src/demo/`: demo mode, its sign-in, limits, notice and reset. `src/http/look.rs`: which site's templates a page uses.
- `src/pdf/`: invoices and receipts. `src/mail.rs`: the SMTP transport.
- `resources/views/`, `resources/css/`, `resources/js/`: templates, stylesheet and TypeScript.
- `database/migrations/`, `database/demo/`: the schema, and the sample content with its photos and itineraries.
- `tests/`: feature tests that run against MySQL. `tests/visual/`: screenshots of Ashween's design with the sample content.

## Deploying

Merge to `main`. GitHub Actions runs every check, then deploys both sites to Laravel Cloud. Security fixes for Rust and npm packages are
merged and deployed the same way without a person, and an issue is opened when one gets stuck.

## Credits

Photos are CC0, from rawpixel, StockSnap and the WordPress photo directory; each one is listed in
[`database/demo/SOURCES.md`](database/demo/SOURCES.md). The fonts are Overpass (SIL Open Font Licence, through `@fontsource-variable/overpass`)
and Noto Sans SC (SIL Open Font Licence, in `resources/fonts`, used in the PDFs).

## Licence

The code is MIT, see [`LICENSE.md`](LICENSE.md). The Ashween Travel name and logo belong to Ashween Travel and are not covered by it.
