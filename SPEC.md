# Spec

A small public site for a travel agency, with an admin panel. It replaced the Laravel PHP app (SmartTT) behind
https://ashween-travel.com and kept its look. CI compares each page with saved screenshots: at least 95% of pixels must match.

**Stack:** Laravel Rust 0.7, MiniJinja views, Tailwind 4, a little plain TypeScript, MySQL 8.4, Halogen 0.8 for `/admin`.
Versions are pinned. Don't upgrade during the build.

## Pages

| Path | What it shows |
| --- | --- |
| `GET /` | Hero with a random active tour photo and a search box, three selling points, featured tours, approved feedback, feedback form |
| `GET /tours/search?q=&category=&limit=` | Search box, matching active tours, "Load More Tours" |
| `GET /tours/{slug}` | Photo, enquiry button, countries, days, nights, tour code, highlights accordion, itinerary download |
| `GET /locale/{en,zh,ms}` | Remembers the language in the session, then goes back |
| `POST /feedback` | Saves feedback as not approved, then goes back with a thank-you message |
| `/admin` | Halogen panel |
| `GET /up` | Health check |

The header, footer and enquiry pop-up are shared. Links to Login and Register stay (they are part of the look) and both open `/admin`.

### Behaviour

- **Tours:** only active, non-deleted tours are public. An inactive, deleted or unknown slug is a 404.
- **Featured tours:** the first 6 active tours by id. "More" shows 6 more each time (`/?tours=12`), and disappears when none are left.
- **Search:** case-insensitive match on name, tour code, category, highlight place, highlight text or country name. An empty `q`
  lists every active tour. `category` filters exactly. `%` and `_` in `q` match literally. 6 results at a time; "Load More Tours"
  raises `limit` by 6. No match shows "No tours found". The query stays in the box.
- **Highlights:** all closed at first; opening one closes the others. Deleted highlights never show. Sorted by `order`.
- **Itinerary:** the button opens the tour's PDF in a new tab.
- **Enquiry pop-up:** lists only the social links that are switched on in settings. Closes with Escape or a click outside.
- **Languages:** English, Malay and Chinese, from `lang/*.json` with the old app's wording. An unsupported language is a 404.
  The default comes from settings. When `multi_language_enable` is off, the language menu is hidden.
- **Feedback form:** `name` optional (max 255), `content` required (max 5000), up to 5 images (JPEG, PNG, WebP or GIF, 5 MB each, checked by
  content). Errors show beside the field and keep the typed text. CSRF protected, and limited to 5 posts a minute per IP.
- **Feedback on the home page:** only approved entries, always escaped. Without any, the section is hidden. Clicking a card opens it
  with its images. Avatars are initials drawn locally; no visitor name goes to a third party.
- **Errors:** 404 pages are plain and do not leak details.
- **Without JavaScript:** every page and the feedback form still work. JavaScript only adds the menus, accordion, pop-ups and carousel.
  No CDN scripts.

## Data

- `users`: scaffold columns plus `role` (nullable) and `deleted_at`.
- `tours`: `tour_code`, `name`, `slug` (unique), `category`, `days`, `nights`, `is_active`, `thumbnail_path`, `itinerary_path`,
  `countries` (JSON list of names), timestamps, `deleted_at`.
- `highlights`: `tour_id`, `place`, `description`, `order`, timestamps, `deleted_at`.
- `feedback`: `name` nullable, `content`, `images` (JSON list of paths), `is_listed` (default false), timestamps, `deleted_at`.
- `settings`: one row with `site_name`, `company_phone`, `company_email`, `company_address` nullable, `default_language`,
  `multi_language_enable`, `{facebook,instagram,whatsapp,twitter}_enable` and `_link`, `tour_categories` (JSON list of names), and
  `default_tour_days`, `default_tour_nights`, `default_tour_active`.

`tours.category` holds the category's name. The old site stored its position in the list (`0` was Asia, `3` Southeast Asia), which a
migration and the export file translate.

Files live on the `public` disk: local in development, a public Laravel Cloud bucket in production. Columns hold paths, never URLs.

### Import

`content:import` loads the tours, highlights, feedback, settings and files of a directory: `content.json` with the files it names beside it.
It loads the sample content in `database/demo` unless `--path` names another. Ashween's own content was loaded once and is not in this repository.

- It keeps the ids, uploads each file, and prints the counts.
- Running it again adds no duplicates and never overwrites a row that already exists, so it can't undo an admin's edit.
- A missing file stops the import with its path, and no row is written.

## Admin (Halogen)

- Only a verified `super_admin` may open the panel. Guests go to the login page; other users get a 403.
- **Dashboard:** active tours, all tours, and feedback waiting for approval. Each links to its list.
- **Tours:** list, search, view, create, edit, delete and restore, also for several tours at once. Fields for every column, image and PDF
  upload, and highlights edited and reordered inside the tour. Category is chosen from the list in settings. Countries, photo and itinerary
  are required. Filter by category, active, deleted and created date; sort by category, days and nights.
- **Feedback:** list newest first, filter by approved, approve, unapprove and delete, also for several entries at once. An admin may add an
  entry with images, which waits for approval like any other. The content of an existing entry is read-only.
- **Site settings:** one page that edits the single row, including the tour categories and the days, nights and active state a new tour
  starts with. A category that a tour uses, deleted tours included, can't be removed.
- **Profile:** an admin changes their own name and password.
- **Forgotten password:** the login page links to a form that emails a reset link, as on the old site. The form gives the same answer whether
  or not an account has the address, and also when sending fails. The link works once, for 60 minutes. An admin who resets their password
  is signed out everywhere else.
- **Mail:** sent over SMTP with implicit TLS, set by `MAIL_HOST`, `MAIL_PORT`, `MAIL_USERNAME` and `MAIL_PASSWORD`. Laravel Rust has no SMTP
  transport, so the app has a small one built on `lettre`. There is no queue worker: mail is delivered in a background task. `log` stays the
  default mailer locally and in tests.
- `user:make-admin --name --email` creates a verified admin. The password comes from the `ADMIN_PASSWORD` environment variable or a prompt, never an argument.
- Without `AGENCY_FEATURES`: no users screen or activity log. Never: registration, notifications, saved views or AI features.

## Two sites from one code base

Ashween Travel and a public demo, "Smart TT", run the same code. Two environment switches tell them apart. Both are off unless set, and
Ashween sets neither, so its site and panel stay as described above.

| Switch | Turns on |
| --- | --- |
| `AGENCY_FEATURES` | Users and roles, packages and flights, bookings and payments, and the activity log |
| `DEMO_MODE` | Demo sign-in, the demo's limits, sample content and its reset. Needs `AGENCY_FEATURES` |

### Users and roles

- Each user has at most one `role`: `super_admin`, `manager`, `staff` or `customer`. It replaces `is_admin`: an admin becomes a
  `super_admin`, anyone else has no role. `user:make-admin` makes a `super_admin`.
- What a role may do is fixed in code, in one place that every policy asks. The old app kept 80 permission rows and screens to edit them;
  those are cut.

| Area | Super Admin | Manager | Staff | Customer |
| --- | --- | --- | --- | --- |
| Tours and highlights | all | all | all | list and view active ones |
| Packages and prices | all | all | all | list and view active ones that have not left |
| Flights | all | all | all | none; they see a package's own flights on its page |
| Bookings | all | all | all except delete and restore | list, view and create their own |
| Payments | list, view, create, delete | list, view, create, delete | list, view and create | view those of their own bookings |
| Feedback | all | all | all except approve and unapprove | none |
| Site settings | all | all | none | none |
| Users | all | all, except Super Admins and that role | list and view | none |
| Activity log | view | view | none | none |
| Dashboard | all counts | all counts | all counts | active tours only |
| Own profile | yes | yes | yes | yes |

- **Without `AGENCY_FEATURES`** only a verified `super_admin` opens the panel, and the Users screens are not found. Any other user gets a 403.
- **With it**, any verified user with a role opens the panel and sees only the menu items, buttons and search results their role allows. A
  request that skips the screen is refused just the same.
- **Users screen:** list with search and a role filter, view, create, edit, delete and restore. Fields: name, email (unique), role, password
  (required on create; left empty on edit it stays as it is). A user made here is verified. Nobody can change their own role or delete
  themselves, so a Super Admin always remains.
- A deleted user can't sign in, is signed out everywhere, and gets no password reset email.

### Packages and flights

A **package** is one departure of a tour: the day it leaves, what it costs and the flights it uses.

- `packages`: `tour_id`, `departs_on` (a date), `is_active`, timestamps, soft deletes. The return date is worked out from the tour's days.
- `package_prices`: `package_id`, `name` ("Adult twin share"), `price_sen`, `seats`, `is_active`, timestamps, soft deletes. A package has at
  least one. Money is whole sen in an integer, always RM, shown as "RM 2,180" and with sen only when there are any. The old app kept prices as text.
- `flights`: `airline_id`, `number` ("MH 851"), `departure_airport_id`, `arrival_airport_id`, `departs_at`, `arrives_at`, `class`, `type`, `price_sen`,
  timestamps, soft deletes. Times are the local times printed on a ticket. A flight must land after it takes off, compared as real moments
  in each airport's time zone. `class`: economy, premium economy, business, first. `type`: outbound, return, domestic.
- `flight_package`: a package's flights in order. One flight can serve several packages.
- `airlines` (name, IATA) and `airports` (name, city, country, IATA, time zone) are short fixed lists loaded by a migration: the ones Malaysian
  agencies use most, and every one the sample content needs. No screens to edit them. The old app's worldwide lists are cut.
- **Packages screen:** list with tour, departure date, price range, seats and active; search by tour; filters for tour, active, departure dates and
  deleted; view, create, edit, delete and restore, also for several at once. Prices are edited inside the package, and flights are picked and ordered
  there. A new package starts with three empty price rows, and the name suggests Adult, Child and Senior. A tour's page lists its packages. A new package can't leave
  in the past; an old one can still be edited.
- **Flights screen:** the same actions, with filters for airline, airports, dates and deleted. A flight that a package uses can't be deleted.
- A tour with packages can't be deleted; make it inactive instead. The message says so.
- **Dashboard:** also counts departures in the next 30 days.
- **An open departure** is an active package of a public tour, that leaves today or later in Malaysia, with an active price. Only these are public.
- **Without `AGENCY_FEATURES`** none of these screens, counts, search results or rules show, and no page reads the tables.

### Bookings and payments

A **booking** holds seats on one package for one or more guests. A **payment** is money the agency has already received; the app never takes money itself.

- `bookings`: `package_id`, `customer_id` (a user, may be empty), `made_by_id`, `contact_name`, `contact_phone`, `notes`, timestamps, soft deletes.
- `booking_guests`: `booking_id`, `package_price_id`, `name`, `price_sen`, timestamps. `price_sen` is copied from the price when the booking is made, so a later
  price change never alters a booking. The booking's total is the sum of its guests. The old app's flat charge for each child is cut: a child has a price row.
- `payments`: `booking_id`, `recorded_by_id`, `kind` (full, deposit, balance), `method` (cash, card), `amount_sen`, `card_last_four`, `paid_at`, timestamps, soft deletes.
- **Cards:** only the last four digits, and they are optional. No full number, expiry or security code is asked for, accepted or stored anywhere. The old app stored them; that is not copied.
- **Seats left** of a price are its seats minus the guests of bookings that are not deleted. It is counted, never stored. Making or restoring a booking locks the
  prices first, so two people can't take the last seat.
- **Making a booking:** choose an open departure, add guests with a name and a price each, then the contact. The server takes the amounts from the database and ignores any the browser sends.
  A customer's booking is always their own. Staff may pick a customer or leave it empty.
- **After that** only the guests' names, the contact and the notes can be edited. To change the departure or the prices, delete the booking and make a new one.
- **Recording a payment:** the kind decides the amount and the server works it out. Full is the whole total and only comes first; deposit is the site setting "Deposit per
  guest" (RM 200) times the guests, at most the total, and only comes first; balance is what is left after a deposit. The booking is locked while it is recorded, so a double click can't pay twice.
- **State** is worked out, never stored: unpaid, deposit paid, or paid.
- A payment can't be edited. A Manager deletes a wrong one, latest first. A booking with payments can't be deleted.
- A package with bookings can't be deleted or moved to another tour, a price with guests can't be removed, and its seats can't go below the seats taken. A deleted booking still counts for the first two.
- **Invoice and receipt:** PDFs made when asked for, never stored. A booking has one invoice, `INV-000012`: agency details, contact, tour, dates, each guest with
  price, total, paid and balance. Each payment has one receipt, `RE-000034`. Whoever may view the booking may open them; anyone else gets a 404. Names in Chinese must print.
- **Bookings screen:** list with number, tour, departure, contact, guests, total, balance and state; search by contact, guest and number; filters for tour, state, departure dates and deleted.
  A booking's page shows the guests, the payments, and the buttons Record payment, Invoice and Receipt.
- **Dashboard:** bookings with a balance to pay, and money received this month in Malaysia. A customer sees the count of their own bookings.
- **Tour page of the demo:** each departure has "Book", which opens the booking form with that departure chosen, after signing in. A price with no seats left says "Sold out"; a departure with none left has no "Book".
- **Without `AGENCY_FEATURES`** none of this shows, runs or is read, and the addresses answer 404.

### Activity log

The panel keeps a history of who changed what and when, with Halogen's own activity log. The old app had one too.

- **Logged:** creating, editing, deleting and restoring any record, saving the site settings, approving feedback, sign-ins, and being refused access.
  An entry holds each field with its value before and after.
- **Payments** are written outside the booking's own columns, so recording one and deleting one each report it: the receipt number, kind, method and amount, never the card digits.
- **Activity page:** the last menu item lists the entries of every screen, newest first. A record's page shows its own history.
- **Who reads it:** Super Admin and Manager, on the page and on each record. Staff and Customers see neither, nor get them by a direct request, though what they do is logged.
- **On the demo** no entry holds a visitor's IP address, since anyone may sign in as a Manager and read the log.
- **Never in it:** a password, a password hash, a reset or session token, a card number or any part of one, also when a form was refused.
- Nobody edits or deletes an entry, and there is no button to put an old value back. The log has no age limit; the demo's reset empties it. It starts empty, with no sample entries.
- **Without `AGENCY_FEATURES`** nothing is written to it, there is no menu item or history, and its address answers 404.

### The demo

`DEMO_MODE` turns the site into "Smart TT", a public demo that anyone may try. It needs `AGENCY_FEATURES`; without it the app doesn't start.

- **Sample content:** 10 tours to Bali, Ha Long Bay, Taipei, Venice, Amsterdam and Paris, with 4 to 6 highlights each, 5 approved and 2
  waiting feedback entries, 2 or 3 packages for each tour with prices and flights, 14 bookings in every state with made-up people, settings for "Smart TT" with made-up contact details, and one account for each role. Text is our own, photos are
  CC0 (`database/demo/SOURCES.md`), and each itinerary is a plain PDF we made. It lives in `database/demo`, apart from Ashween's content.
- **Sign-in:** the login page offers "Try the demo as" with a button for each role. No password is shown or needed, and the email and password form is hidden.
  The demo accounts have no usable password.
- **What visitors can do:** everything their role allows, except the limits below. What they change is public until the next reset.
- **Limits, enforced on the server:** no file uploads anywhere; no changes to users, profile names or passwords; no password reset; no email
  is sent; the site name, contact details and social links are read-only. A new tour gets a sample photo and PDF, since it can't have its own.
- **Look:** the demo's public pages have their own design, "Departures": airport-sign yellow and navy, set in Overpass, with the tours as a
  departures board. Same addresses, data, languages and forms as Ashween, in its own templates and stylesheet, so Ashween's pages load none of
  it. Nothing on them claims what the demo doesn't have: no Stripe, Algolia, "Register" or price promises.
  - **Home:** "Next departures from Kuala Lumpur": the next open departures, soonest first, at most one for each tour, with date, tour,
    days and the lowest price. With no open departure it shows tours without dates, under "Where to next from Kuala Lumpur?". Choosing a row shows its photo and first highlight; without JavaScript each row
    is a link to its tour. Then search, what travellers said, and the feedback form without images.
  - **Search:** the keyword and category at the top, the number of tours found, and the same board rows with a photo, the next departure and "from" price.
  - **Tour:** name, photo, country, days, nights and code, the highlights in order with their text open, the itinerary PDF and the enquiry pop-up. Open departures are listed with
    their dates, each price and the flights.
- **Reset:** `demo:reset` puts the sample content back. The first page view 30 days or more after the last reset does the same, once, even when many visitors
  arrive together. There is no timer, so the site can sleep. A reset signs everyone out.
- **Sample departures** are stored as days from the reset, spread over 7 to 150 days, so there are always some to show at the next monthly reset.
- **Safety:** `demo:reset` deletes data, so it refuses to run without `DEMO_MODE`, and also when the database holds tours, feedback or users but
  no record of an earlier demo reset. Ashween's database can never pass both checks.
- **Notices:** every public page and the panel say that this is a demo, that changes are public, and when it was last reset. Pages carry `noindex`.

## Cut from the old app

This is the list for Ashween. What `AGENCY_FEATURES` turns on is described above.

Bookings, payments, Stripe, packages, prices, flights, airlines, airports, Algolia (its small logo stays so the page looks the same),
chatbot, Microsoft login, registration, activity log, currency, time zone, site mode and company registration settings (nothing shows them), Redis, queue workers, websockets, public API, React on public pages, responsive image variants.

## How we test

Every behaviour starts with a failing test: a red commit, then a green commit, both in the PR. Never weaken, skip or delete a test.

- `cargo test`: feature tests against MySQL.
- `npm run test:visual -- <url>`: full-page screenshots at 390, 768 and 1440px against `tests/visual/baseline`, taken from the live design with the sample content.
  Home, search and 3 tours in English, home in Malay and Chinese. At most 5% of pixels may differ, and a height difference counts as
  different pixels. The random home hero is replaced with a fixed photo on both sides. Nothing is masked.

## Delivery

GitHub Actions runs every check on pull requests and `main`. A green `main` calls two Laravel Cloud deploy hooks, one for Ashween and one for the demo. Cloud's own push-to-deploy is off.

Security fixes ship by themselves. Dependabot opens a pull request for a vulnerable Rust or npm package, CI merges it when the tests and the visual check pass, then runs again on `main` and deploys. If any of that fails, CI opens an issue assigned to the owner. `audit.yml` checks every package once a week in case Dependabot missed one. It also reads the advisories that Laravel Rust and Halogen publish on their own repositories, which Dependabot may not know; those open an issue, and someone updates by hand.

1. Data and import
2. Public pages
3. Admin
4. Feedback
