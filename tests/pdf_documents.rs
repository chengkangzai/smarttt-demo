//! The invoice and the receipt: the text a reader sees in the PDF, names that wrap, many guests that run on to a second
//! page, totals that stay together, Chinese that prints, and fonts that are found where the app runs.

#[path = "support/pdf_text.rs"]
mod pdf_text;

use std::path::Path;

use app::models::{Booking, BookingGuest, Package, PackagePrice, Payment, PaymentKind, PaymentMethod, Tour};
use app::pdf::fonts::FONT_DIR;
use app::pdf::{Block, Compression, Sheet, render, sheets};
use laravel::model::create;
use laravel::testing::prelude::*;

fn sheet(guests: Vec<(String, String)>) -> Sheet {
    Sheet {
        title: "Invoice".into(),
        number: "INV-000012".into(),
        date: "24 Dec 2026".into(),
        agency_name: "Smart TT".into(),
        agency_lines: vec![
            "1 Example Street, Example City".into(),
            "+60 3-5550 0100, hello@example.com".into(),
        ],
        left: Block {
            heading: "Bill to".into(),
            lines: vec!["Lim Wei Jie".into(), "+60 12-555 0101".into()],
        },
        right: Block {
            heading: "Tour".into(),
            lines: vec![
                "Bali Heritage (BAL-001)".into(),
                "Departs 7 Feb 2027, returns 11 Feb 2027".into(),
            ],
        },
        table_head: ("Guest".into(), "Price".into()),
        table: guests,
        totals: vec![
            ("Total".into(), "RM 4,360".into()),
            ("Paid".into(), "RM 400".into()),
            ("Balance".into(), "RM 3,960".into()),
        ],
        notes: vec!["Received RM 400 on 5 Jan 2027 (RE-000034).".into()],
    }
}

fn guests(count: usize) -> Vec<(String, String)> {
    (1..=count)
        .map(|number| {
            (
                format!("Guest {number} Siti Nurhaliza binti Tan"),
                "RM 2,180".to_string(),
            )
        })
        .collect()
}

#[test]
fn the_text_in_the_pdf_is_what_the_sheet_says() {
    let rendered = render(&sheet(guests(2)), Compression::Off).unwrap();

    assert!(rendered.bytes.starts_with(b"%PDF-"));
    let text = pdf_text::text(&rendered.bytes);
    for expected in [
        "Smart TT",
        "1 Example Street, Example City",
        "INVOICE",
        "INV-000012",
        "24 Dec 2026",
        "BILL TO",
        "Lim Wei Jie",
        "+60 12-555 0101",
        "Bali Heritage (BAL-001)",
        "Departs 7 Feb 2027, returns 11 Feb 2027",
        "Guest 1 Siti Nurhaliza binti Tan",
        "Guest 2 Siti Nurhaliza binti Tan",
        "RM 2,180",
        "Total",
        "RM 4,360",
        "Paid",
        "RM 400",
        "Balance",
        "RM 3,960",
        "Received RM 400 on 5 Jan 2027 (RE-000034).",
        "Page 1 of 1",
    ] {
        assert!(
            text.lines().any(|line| line == expected),
            "{expected:?} is not in the PDF:\n{text}"
        );
    }
    assert_eq!(rendered.pages, 1);
}

#[test]
fn a_name_in_chinese_prints_and_loads_the_second_font_only_for_it() {
    let plain = render(&sheet(guests(2)), Compression::Off).unwrap();
    assert!(!plain.used_noto, "Noto Sans SC is read only when a character needs it");
    assert!(!String::from_utf8_lossy(&plain.bytes).contains("NotoSansSC"));

    let mut with_chinese = sheet(guests(1));
    with_chinese
        .table
        .push(("林伟杰 Lim Wei Jie".into(), "RM 2,180".into()));
    with_chinese.left.lines[0] = "陈美玲".into();
    let rendered = render(&with_chinese, Compression::Off).unwrap();

    assert!(rendered.used_noto);
    assert!(String::from_utf8_lossy(&rendered.bytes).contains("NotoSansSC"));
    let text = pdf_text::text(&rendered.bytes);
    assert!(text.contains("林伟杰"), "{text}");
    assert!(text.contains("陈美玲"), "{text}");
    assert!(
        text.contains("Lim Wei Jie"),
        "the Latin of the same line is set in Overpass: {text}"
    );
}

#[test]
fn a_long_name_wraps_inside_its_column_in_every_script() {
    let long_word = "A".repeat(160);
    let long_chinese = "王".repeat(60);
    let long_words = "Muhammad Bin Abdullah Ibrahim Al-Rashid ".repeat(5).trim().to_string();
    let mut sheet = sheet(Vec::new());
    sheet.table = vec![
        (long_word.clone(), "RM 1".into()),
        (long_chinese.clone(), "RM 2".into()),
        (long_words.clone(), "RM 3".into()),
    ];

    let rendered = render(&sheet, Compression::Off).unwrap();
    let lines = pdf_text::pages(&rendered.bytes).concat();

    for (whole, name) in [
        (long_word, "a word without a space"),
        (long_chinese, "a name in Chinese"),
        (long_words, "a long name"),
    ] {
        let pieces: Vec<&String> = lines
            .iter()
            .filter(|line| !line.is_empty() && whole.contains(line.trim()))
            .collect();
        assert!(pieces.len() >= 2, "{name} was not wrapped: {pieces:?}");
        assert_eq!(
            pieces.iter().map(|piece| piece.replace(' ', "")).collect::<String>(),
            whole.replace(' ', ""),
            "{name} lost or repeated something"
        );
        assert!(
            pieces.iter().all(|piece| piece.chars().count() < 100),
            "{name} has a line that is not a wrapped one"
        );
    }
    assert_eq!(rendered.pages, 1);
}

#[test]
fn many_guests_run_on_to_a_second_page_with_the_heading_again_and_the_totals_together() {
    let rendered = render(&sheet(guests(30)), Compression::Off).unwrap();
    let pages = pdf_text::pages(&rendered.bytes);

    assert_eq!(pages.len(), 2, "30 guests need two pages");
    let on = |page: usize, text: &str| pages[page].iter().filter(|line| line.as_str() == text).count();
    assert_eq!(
        (on(0, "GUEST"), on(1, "GUEST")),
        (1, 1),
        "the heading of the table comes back"
    );
    let listed: usize = (0..2)
        .map(|page| pages[page].iter().filter(|line| line.starts_with("Guest ")).count())
        .sum();
    assert_eq!(listed, 30, "every guest is on one page");
    for word in ["Total", "Paid", "Balance"] {
        let places: Vec<usize> = (0..2).filter(|page| on(*page, word) == 1).collect();
        assert_eq!(places.len(), 1, "{word} is on one page");
    }
    let page_of = |word: &str| (0..2).find(|page| on(*page, word) == 1).unwrap();
    assert_eq!(
        (page_of("Total"), page_of("Paid")),
        (page_of("Balance"), page_of("Balance")),
        "the totals are split"
    );
    assert!(pages[0].contains(&"Page 1 of 2".to_string()) && pages[1].contains(&"Page 2 of 2".to_string()));
}

#[test]
fn totals_that_do_not_fit_under_the_last_guest_move_to_the_next_page_together() {
    // Find a count of guests that fills the first page up to its last line, so the totals cannot follow.
    let mut checked = 0;
    for count in 20..=30 {
        let pages = pdf_text::pages(&render(&sheet(guests(count)), Compression::Off).unwrap().bytes);
        let on = |page: usize, text: &str| pages[page].iter().filter(|line| line.as_str() == text).count();
        let total_page = (0..pages.len()).find(|page| on(*page, "Total") == 1).unwrap();
        for word in ["Paid", "Balance"] {
            assert_eq!(on(total_page, word), 1, "{count} guests: {word} is apart from Total");
        }
        checked += usize::from(pages.len() == 2);
    }
    assert!(checked > 0, "some count of guests made two pages");
}

#[test]
fn compressed_output_is_the_default_and_is_a_pdf_too() {
    let compressed = render(&sheet(guests(2)), Compression::On).unwrap();
    let plain = render(&sheet(guests(2)), Compression::Off).unwrap();

    assert!(compressed.bytes.starts_with(b"%PDF-"));
    assert!(compressed.bytes.len() < plain.bytes.len());
}

#[test]
fn the_fonts_and_their_licences_are_in_the_directory_the_app_runs_from() {
    // The tests run from the repository, as the app does, and `database/demo` is found the same way.
    assert!(Path::new("database/demo/content.json").exists());
    for file in [
        "Overpass-Regular.ttf",
        "Overpass-Bold.ttf",
        "Overpass-OFL.txt",
        "NotoSansSC-Regular.otf",
        "NotoSansSC-OFL.txt",
    ] {
        assert!(Path::new(FONT_DIR).join(file).exists(), "{FONT_DIR}/{file} is missing");
    }
    let licence = std::fs::read_to_string(Path::new(FONT_DIR).join("NotoSansSC-OFL.txt")).unwrap();
    assert!(licence.contains("SIL OPEN FONT LICENSE"));
}

async fn booking_with(name: &str, count: usize) -> laravel::Result<Booking> {
    let tour = create!(Tour::factory() { name: "Bali Heritage", tour_code: "BAL-001" }).await?;
    let package = create!(Package::factory() { tour: &tour }).await?;
    let price = create!(PackagePrice::factory() { package: &package, price_sen: 218_000, seats: 100 }).await?;
    let booking = create!(Booking::factory() { package: &package, contact_name: name }).await?;
    for number in 0..count {
        create!(BookingGuest::factory() { booking: &booking, package_price: &price, name: format!("Guest {number}"), price_sen: 218_000 }).await?;
    }

    Ok(booking)
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_invoice_of_a_booking_reads_from_the_booking(_app: Application) -> laravel::Result<()> {
    let booking = booking_with("林伟杰", 2).await?;
    create!(Payment::factory() { booking: &booking, kind: PaymentKind::Deposit, amount_sen: 40_000_u32, method: PaymentMethod::Cash }).await?;
    let user = app::models::User::factory()
        .role(app::models::Role::Manager)
        .create()
        .await?;

    let booking = sheets::reachable_booking(Some(&user), booking.id)
        .await?
        .expect("the booking");
    let sheet = sheets::invoice(&booking).await?;
    let rendered = render(&sheet, Compression::Off)?;
    let text = pdf_text::text(&rendered.bytes);

    for expected in [
        booking.number().as_str(),
        "林伟杰",
        "Bali Heritage (BAL-001)",
        "Guest 0",
        "Guest 1",
        "RM 2,180",
        "RM 4,360",
        "RM 400",
        "RM 3,960",
    ] {
        assert!(
            text.lines().any(|line| line.contains(expected)),
            "{expected:?}:\n{text}"
        );
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_agency_features)]
async fn the_receipt_of_a_payment_says_what_was_received_and_what_is_left(_app: Application) -> laravel::Result<()> {
    let booking = booking_with("Lim Wei Jie", 2).await?;
    let first = create!(Payment::factory() { booking: &booking, kind: PaymentKind::Deposit, amount_sen: 40_000_u32, method: PaymentMethod::Card, card_last_four: "4242" }).await?;
    let second = create!(Payment::factory() { booking: &booking, kind: PaymentKind::Balance, amount_sen: 396_000_u32, method: PaymentMethod::Cash }).await?;
    let user = app::models::User::factory()
        .role(app::models::Role::Manager)
        .create()
        .await?;

    let (payment, booking) = sheets::reachable_payment(Some(&user), first.id)
        .await?
        .expect("the payment");
    let text = pdf_text::text(&render(&sheets::receipt(&payment, &booking).await?, Compression::Off)?.bytes);
    for expected in [
        first.number().as_str(),
        "RECEIPT",
        "Deposit, card ending 4242",
        "RM 400",
        "RM 4,360",
        "RM 3,960",
    ] {
        assert!(
            text.lines().any(|line| line.contains(expected)),
            "{expected:?}:\n{text}"
        );
    }
    assert!(
        !text.contains("4242 4242"),
        "only the last four digits are ever printed"
    );

    let (payment, booking) = sheets::reachable_payment(Some(&user), second.id)
        .await?
        .expect("the payment");
    let text = pdf_text::text(&render(&sheets::receipt(&payment, &booking).await?, Compression::Off)?.bytes);
    for expected in [
        second.number().as_str(),
        "Balance, cash",
        "RM 3,960",
        "RM 4,360",
        "RM 0",
    ] {
        assert!(
            text.lines().any(|line| line.contains(expected)),
            "{expected:?}:\n{text}"
        );
    }

    Ok(())
}

#[test]
fn whatever_the_numbers_the_text_reads_back_as_it_was_written() {
    // The codes of the glyphs change with the digits, and any byte may be one of them.
    for id in (1..400).step_by(7) {
        let mut one = sheet(guests(1));
        one.number = format!("INV-{id:06}");
        one.totals[2].1 = format!("RM {},{:03}", id * 7, id * 13 % 1000);
        let text = pdf_text::text(&render(&one, Compression::Off).unwrap().bytes);

        assert!(text.lines().any(|line| line == one.number), "{id}: {text}");
        assert!(text.lines().any(|line| line == one.totals[2].1), "{id}: {text}");
    }
}

#[test]
fn a_receipt_reads_back_whatever_numbers_it_and_its_invoice_have() {
    // A receipt has enough different characters that some of its glyph codes are the bytes of a bracket.
    for id in 1..60 {
        let receipt = Sheet {
            title: "Receipt".into(),
            number: format!("RE-{:06}", id * 7),
            date: "25 Dec 2026".into(),
            agency_name: "Ashween Travel".into(),
            agency_lines: vec![", ".into()],
            left: Block {
                heading: "Received from".into(),
                lines: vec!["Lim Wei Jie".into(), "+60 12-555 0100".into()],
            },
            right: Block {
                heading: format!("For invoice INV-{id:06}"),
                lines: vec![
                    "Bali Heritage (BAL-001)".into(),
                    "Departs 23 Jan 2027, returns 23 Jan 2027".into(),
                ],
            },
            table_head: ("Payment".into(), "Amount".into()),
            table: vec![("Deposit, card ending 4242".into(), "RM 400".into())],
            totals: vec![
                ("Invoice total".into(), "RM 4,360".into()),
                ("Paid to date".into(), "RM 400".into()),
                ("Balance after this payment".into(), "RM 3,960".into()),
            ],
            notes: Vec::new(),
        };
        let text = pdf_text::text(&render(&receipt, Compression::Off).unwrap().bytes);

        for expected in [
            "RM 3,960",
            "RM 4,360",
            receipt.number.as_str(),
            "Balance after this payment",
        ] {
            assert!(text.lines().any(|line| line == expected), "{id}, {expected}:\n{text}");
        }
    }
}
