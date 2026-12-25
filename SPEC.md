# Smart TT

"Smart TT" is a made-up travel agency. The app is a small public site with a Halogen admin panel at `/admin`. It is a learning
project and a demo: no real booking or payment happens.

**Stack:** Laravel Rust 0.5, MiniJinja views, plain CSS and TypeScript built with Vite, MySQL 8.4, Halogen 0.6. Versions are pinned.

## Public pages

| Path | What it shows |
| --- | --- |
| `GET /` | "Next departures": the next open departures, soonest first, one for each tour, with the lowest price. Without an open departure, the tours. Then search, approved feedback and the feedback form |
| `GET /tours/search?q=&category=&limit=` | The tours that match, as board rows with the next departure and the "from" price, and "Show more tours" |
| `GET /tours/{slug}` | Photo, facts, highlights in order, itinerary PDF, enquiry pop-up and the open departures with prices and flights |
| `GET /bookings/{id}/invoice.pdf`, `GET /payments/{id}/receipt.pdf` | The invoice and the receipt, for whoever may view the booking |
| `GET /locale/{en,zh,ms}` | Remembers the language in the session, then goes back |
| `POST /feedback` | Saves feedback as not approved, then goes back with a thank-you message |
| `GET /demo/roles`, `POST /demo/sign-in/{role}` | The demo's sign-in buttons (404 unless `DEMO_MODE`) |
| `/admin` | The panel |
| `GET /up` | Health check |

- **Tours:** only active, non-deleted tours are public; any other slug is a 404.
- **Search:** case-insensitive match on name, tour code, category, highlight place or text, or country. An empty `q` lists every active
  tour, `category` filters exactly, and `%` and `_` match literally. Results come 6 at a time.
- **Languages:** English, Malay and Chinese, from `lang/*.json`. An unsupported language is a 404. The default comes from settings, and
  the language menu is hidden when `multi_language_enable` is off.
- **Feedback form:** `name` optional (max 255), `content` required (max 5000), up to 5 images (JPEG, PNG, WebP or GIF, 5 MB each, checked by
  content). CSRF protected, 5 posts a minute for each IP, with a hidden field for bots. Only approved entries are shown, always escaped.
- **Without JavaScript** every page and the form still work. There are no third-party scripts, fonts or requests.

## Data

- `users`: `name`, `email` (unique), `password`, `role` (nullable), timestamps, `deleted_at`.
- `tours`: `tour_code`, `name`, `slug` (unique), `category` (a name), `days`, `nights`, `is_active`, `thumbnail_path`, `itinerary_path`,
  `countries` (JSON list), timestamps, `deleted_at`. `highlights`: `tour_id`, `place`, `description`, `order`.
- `feedback`: `name`, `content`, `images` (JSON paths), `is_listed`, timestamps, `deleted_at`.
- `settings`: one row with the site name, contact details, language, social links (each on or off), `tour_categories`, the days, nights and
  active state of a new tour, and `deposit_per_guest_sen`.
- `packages`: one departure of a tour (`tour_id`, `departs_on`, `is_active`). `package_prices`: `name`, `price_sen`, `seats`, `is_active`.
  A package has at least one price.
- `airlines` and `airports` are fixed lists loaded by a migration. `flights`: airline, number, two airports, local `departs_at` and
  `arrives_at`, `class` (economy, premium economy, business, first), `type` (outbound, return, domestic), `price_sen`. `flight_package`
  orders a package's flights; a flight can serve several packages.
- `bookings`: `package_id`, `customer_id` (may be empty), `made_by_id`, contact name and phone, notes. `booking_guests`: `package_price_id`,
  `name`, `price_sen`. `payments`: `booking_id`, `recorded_by_id`, `kind`, `method`, `amount_sen`, `card_last_four`, `paid_at`.
- `activity_log` (Halogen's), `demo_resets` (one row for each demo reset), `sessions`, `cache`.

Files live on the `public` disk. Columns hold paths, never URLs. Money is whole sen in an integer, always RM, shown as "RM 2,180", with sen
only when there are any. Flight times are the local times printed on a ticket; a flight must land after it takes off, compared as real
moments in each airport's time zone.

## Roles

Each user has at most one `role`: `super_admin`, `manager`, `staff` or `customer`. What a role may do is fixed in code, in one place that every
policy asks (`Role::may`). The panel opens for a verified, not deleted user with a role, and shows only what the role allows. A request that
skips the screen is refused just the same.

| Area | Super Admin | Manager | Staff | Customer |
| --- | --- | --- | --- | --- |
| Tours and highlights | all | all | all | list and view active ones |
| Packages and prices | all | all | all | list and view active ones that have not left |
| Flights | all | all | all | none |
| Bookings | all | all | all except delete and restore | list, view and create their own |
| Payments | list, view, create, delete | list, view, create, delete | list, view, create | view those of their own bookings |
| Feedback | all | all | all except approve | none |
| Site settings | all | all | none | none |
| Users | all | all, except Super Admins and that role | list and view | none |
| Activity log | view | view | none | none |
| Dashboard | all counts | all counts | all counts | active tours |
| Own profile | yes | yes | yes | yes |

- **Users screen:** name, email, role and password (required on create; empty on edit keeps it). Nobody changes their own role or deletes
  themselves. Only a Super Admin changes a Super Admin. A deleted user can't sign in and is signed out everywhere.
- `user:make-admin --name --email` makes a verified Super Admin. The password comes from `ADMIN_PASSWORD` or a prompt, never an argument.

## Departures

- **An open departure** is an active package of a public tour that leaves today or later in Malaysia and has an active price.
- A new package can't leave in the past. A tour with packages, a package with bookings and a flight that a package uses can't be deleted.
  A price with guests can't be removed, and its seats can't go below the seats taken.
- **Seats left** of a price are its seats minus the guests of bookings that are not deleted. They are counted, never stored.

## Bookings and payments

- **Making a booking:** choose an open departure, add guests with a price each, then the contact. The server takes the amounts from the
  database and ignores any the browser sends. A customer's booking is always their own. The prices are locked while a booking is made or
  restored, so two people can't take the last seat. A guest keeps the price it was given, whatever the price becomes later.
- **After that** only the guests' names, the contact and the notes can be edited.
- **Recording a payment:** the kind decides the amount. Full is the whole total and only comes first. Deposit is "Deposit per guest" (RM 200
  at first) times the guests, at most the total, and only comes first. Balance is what is left after a deposit. The booking is locked while it is
  recorded, so a double click can't pay twice. A payment can't be edited; a Manager deletes a wrong one, latest first. A booking with payments
  can't be deleted.
- **State** is worked out, never stored: unpaid, deposit paid, or paid.
- **Cards:** only the last four digits, optional. No full number, expiry or security code is asked for, accepted or stored.
- **Invoice and receipt:** PDFs made when asked for, never stored. Numbers look like `INV-000012` and `RE-000034`. Anyone who may not view the
  booking gets a 404. Chinese names print.

## Activity log

- Creating, editing, deleting and restoring any record, saving the settings, approving feedback, sign-ins and refused access are logged with each
  field before and after. Recording or deleting a payment reports the receipt number, kind, method and amount.
- Super Admin and Manager read it, on the Activity page and on each record. Nobody edits or deletes an entry.
- **Never in it:** a password or hash, a reset or session token, a card number or any part of one, also when a form was refused.

## Demo mode

`DEMO_MODE=true` makes the site a public demo. Off, it is a normal site with Halogen's own login.

- **Sample content** (`database/demo`): 10 tours with 4 to 6 highlights each, 2 or 3 departures for each tour with prices and flights, 7 feedback
  entries (5 approved), 14 bookings in every state, settings, and one account for each role, all made up. Photos are CC0
  (`database/demo/SOURCES.md`); the itineraries are plain PDFs made for the demo.
- **Sign-in:** the login page offers a button for each role. No password is shown or needed, and the email form is hidden. The demo accounts
  have no usable password.
- **Limits, enforced on the server:** no file uploads; no changes to users, profile names or passwords; no password reset; no email; the site
  name, contact details and social links are read-only. A new tour takes a sample tour's photo and PDF.
- **Reset:** `demo:reset` puts the sample content back and signs everyone out. The first page view 30 days or more after the last reset does
  the same, once, even when many visitors arrive together. Departures are stored as days from the reset.
- **Safety:** `demo:reset` deletes data, so it refuses to run without `DEMO_MODE`, and when the database holds tours, feedback or users but no
  record of an earlier reset.
- **Notices:** every public page and the panel say it is a demo, that changes are public, and when it was last reset. The pages are `noindex`
  and no entry of the activity log holds a visitor's IP address.

## Mail

SMTP with implicit TLS, set by `MAIL_HOST`, `MAIL_PORT`, `MAIL_USERNAME` and `MAIL_PASSWORD`, on a small transport built on `lettre`. Mail goes
out in a background task. `log` is the default mailer, and the demo always uses it. The login page links to a password reset that answers the same
whether or not an account has the address; the link works once, for 60 minutes.

## Out of scope

Registration, notifications, saved views, AI features and taking real payments.

## Tests

`bin/check` runs what CI runs: TypeScript types, frontend lint and format, the asset build, `cargo fmt --check`, clippy with warnings denied,
and `cargo test` against MySQL.
