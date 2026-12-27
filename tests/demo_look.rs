//! The demo's public pages have their own design, "Departures", in their own templates and assets. Ashween's pages
//! keep theirs.

use app::models::{Highlight, Tour};
use laravel::storage;
use laravel::testing::prelude::*;

const BALI: &str = "bali-temples-and-rice-terraces";

/// Starts the demo's sample content with the first page view and returns that page.
async fn first_visit(app: &Application) -> laravel::Result<String> {
    storage::fake("public")?;

    Ok(app.get("/").await.assert_ok().text())
}

/// The first page view, then the home page once the sample departures are gone: the board then lists the tours alone.
async fn first_visit_without_departures(app: &Application) -> laravel::Result<String> {
    first_visit(app).await?;
    for table in [
        "payments",
        "booking_guests",
        "bookings",
        "flight_package",
        "package_prices",
        "packages",
        "flights",
    ] {
        laravel::db::table(table).delete().await?;
    }

    Ok(app.get("/").await.assert_ok().text())
}

fn count(page: &str, needle: &str) -> usize {
    page.matches(needle).count()
}

fn tags<'a>(page: &'a str, start: &str) -> Vec<&'a str> {
    page.match_indices(start)
        .map(|(n, _)| &page[n..n + page[n..].find('>').unwrap()])
        .collect()
}

// Which templates and assets each switch loads

#[laravel::test]
async fn ashween_keeps_its_templates_and_assets(app: Application) {
    for path in ["/", "/tours/search"] {
        app.get(path)
            .await
            .assert_ok()
            .assert_dont_see("data-look=")
            .assert_see("/build/assets/app-")
            .assert_dont_see("/build/assets/smarttt-");
    }
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_demo_loads_its_own_templates_and_assets(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    for path in ["/", "/tours/search", &format!("/tours/{BALI}")] {
        app.get(path)
            .await
            .assert_ok()
            .assert_see("<html lang=\"en\" data-look=\"smarttt\">")
            .assert_see("/build/assets/smarttt-")
            .assert_dont_see("/build/assets/app-")
            .assert_dont_see("/icons/sprite.svg");
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_slow_down_page_is_the_demos_too(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;
    for _ in 0..5 {
        app.post("/feedback").form([("content", "Hello")]).await;
    }

    app.post("/feedback")
        .form([("content", "Hello again")])
        .await
        .assert_status(429)
        .assert_see("data-look=\"smarttt\"")
        .assert_see("/build/assets/smarttt-")
        .assert_see_text("Please slow down")
        .assert_see_text("Smart TT");

    Ok(())
}

// Home

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_is_a_board_of_the_first_six_tours_with_country_name_and_days(app: Application) -> laravel::Result<()> {
    let page = first_visit_without_departures(&app).await?;

    assert_eq!(count(&page, "data-board-row"), 6);
    assert_eq!(count(&page, "<h1"), 1);
    assert!(
        !page.contains("Venice After Dark"),
        "the seventh tour is not on the board"
    );
    assert!(!page.contains("RM"), "prices come in a later change");

    app.get("/")
        .await
        .assert_see_text("Where to next from Kuala Lumpur?")
        .assert_see_text_in_order(&[
            "Indonesia",
            "Bali Temples and Rice Terraces",
            "5 days",
            "Indonesia",
            "Bali Highlands and Lake Temple",
            "4 days",
            "Vietnam",
            "Ha Long Bay and Hanoi",
            "Taiwan",
            "Italy",
            "Venice Canals by Gondola",
            "6 days",
            "All tours",
        ])
        .assert_see("href=\"/tours/bali-highlands-and-lake-temple\"")
        .assert_see("href=\"/tours/search\"");

    app.get("/?tours=12")
        .await
        .assert_ok()
        .assert_dont_see("Venice After Dark");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_chooses_the_first_row_and_the_panel_shows_its_tour(app: Application) -> laravel::Result<()> {
    let page = first_visit(&app).await?;

    assert_eq!(count(&page, "data-chosen"), 1);
    let chosen = page.find("data-chosen").unwrap();
    assert!(chosen < page.find("ha-long-bay-and-hanoi").unwrap());

    app.get("/")
        .await
        .assert_see("id=\"panel-photo\"")
        .assert_see("bali-gate.jpg")
        .assert_see_text("Climb to the famous split gate early in the morning")
        .assert_see_text("See the itinerary")
        .assert_see(&format!("id=\"panel-link\" href=\"/tours/{BALI}\""));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_searches_and_quotes_the_newest_feedback_first_with_the_rest_folded_away(
    app: Application,
) -> laravel::Result<()> {
    let page = first_visit(&app).await?;

    app.get("/")
        .await
        .assert_see_text("Know where you want to go?")
        .assert_see("action=\"/tours/search\"")
        .assert_see("method=\"GET\"")
        .assert_see("<label for=\"q\"")
        .assert_see_text("City, country or tour code")
        .assert_see("name=\"q\"")
        .assert_see_text("Find tours")
        .assert_see_text_in_order(&[
            "What travellers said",
            "Daniel Weber",
            "More from travellers",
            "Sarah Okafor",
        ]);

    assert_eq!(count(&page, "<details class=\"more\""), 1);
    let folded = page.find("<details class=\"more\"").unwrap();
    assert!(page[..folded].contains("Daniel Weber"));
    assert!(!page[..folded].contains("Sarah Okafor"));
    assert!(page[folded..].contains("Mei Lin Tan"));
    assert!(
        !page.contains("Hannah Lim"),
        "feedback waiting for approval stays hidden"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_feedback_form_has_name_and_content_and_no_images(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    app.get("/")
        .await
        .assert_see("action=\"/feedback\"")
        .assert_see("method=\"POST\"")
        .assert_see("name=\"_token\"")
        .assert_see("name=\"website\"")
        .assert_see("tabindex=\"-1\"")
        .assert_see("<label for=\"name\"")
        .assert_see("<label for=\"content\"")
        .assert_see("name=\"name\"")
        .assert_see("name=\"content\"")
        .assert_dont_see("images[]")
        .assert_dont_see("multipart");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_feedback_form_shows_its_errors_old_values_and_thanks(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let refused = app.post("/feedback").form([("name", "Mina"), ("content", "")]).await;
    app.get("/")
        .with_cookies_from(&refused)
        .await
        .assert_ok()
        .assert_see("value=\"Mina\"")
        .assert_see("aria-invalid=\"true\"")
        .assert_see("id=\"content-error\"")
        .assert_see("role=\"alert\"");

    let sent = app
        .post("/feedback")
        .form([("name", "Mina"), ("content", "Lovely trip")])
        .await;
    sent.assert_redirect_to("/#feedback");
    app.get("/")
        .with_cookies_from(&sent)
        .await
        .assert_see("role=\"status\"")
        .assert_see_text("Thank you!")
        .assert_see_text("Your feedback has been submitted.");

    Ok(())
}

// Search

#[laravel::test(app = app::testing::with_demo_mode)]
async fn search_counts_the_tours_found_and_keeps_the_keyword_and_category(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let page = app
        .get("/tours/search")
        .await
        .assert_ok()
        .assert_see_text("10 tours")
        .assert_see("<label for=\"q\"")
        .assert_see("<label for=\"category\"")
        .assert_see_text("Show more tours")
        .assert_see("limit=12")
        .text();
    assert_eq!(count(&page, "<h1"), 1);
    assert_eq!(count(&page, "data-board-row"), 6);

    app.get("/tours/search?q=Bali&category=Southeast%20Asia")
        .await
        .assert_ok()
        .assert_see_text("3 tours")
        .assert_see("value=\"Bali\"")
        .assert_see("<option value=\"Southeast Asia\" selected>")
        .assert_dont_see_text("Show more tours");

    app.get("/tours/search?q=Ha%20Long")
        .await
        .assert_see_text("1 tour")
        .assert_dont_see_text("1 tours");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn search_with_no_match_says_so_and_links_to_all_tours(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let page = app
        .get("/tours/search?q=zzzz")
        .await
        .assert_ok()
        .assert_see_text("No tours match")
        .assert_see_text("All tours")
        .assert_see("href=\"/tours/search\"")
        .assert_see("value=\"zzzz\"")
        .assert_dont_see_text("0 tours")
        .text();
    assert_eq!(count(&page, "<h1"), 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn search_rows_carry_a_photo_every_country_and_the_code(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;
    Tour::factory()
        .state(|tour, _| {
            tour.name("Two Country Trip")
                .slug("two-country-trip")
                .tour_code("TWO_01")
                .days(3)
                .countries(vec!["Malaysia".to_string(), "Thailand".to_string()])
                .thumbnail_path("tours/thumbnails/two.jpg")
        })
        .create()
        .await?;

    let page = app
        .get("/tours/search?q=Two%20Country")
        .await
        .assert_ok()
        .assert_see_text("Malaysia, Thailand")
        .assert_see_text("TWO_01")
        .assert_see_text("3 days")
        .assert_see("/storage/tours/thumbnails/two.jpg")
        .assert_see("alt=\"Photo of Two Country Trip\"")
        .text();
    let img: Vec<_> = tags(&page, "<img")
        .into_iter()
        .filter(|tag| tag.contains("two.jpg"))
        .collect();
    assert!(
        img[0].contains("width=\"") && img[0].contains("height=\""),
        "{}",
        img[0]
    );

    Ok(())
}

// Tour

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_page_has_its_facts_its_photo_and_the_highlights_in_order(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let page = app
        .get(format!("/tours/{BALI}"))
        .await
        .assert_ok()
        .assert_see_text("Bali Temples and Rice Terraces")
        .assert_see_text_in_order(&[
            "Country",
            "Indonesia",
            "Length",
            "5 days",
            "Stay",
            "4 nights",
            "Tour code",
            "DEMO_BALI_GATE",
        ])
        .assert_see("class=\"facts\"")
        .assert_see("bali-gate.jpg")
        .assert_see("alt=\"Photo of Bali Temples and Rice Terraces\"")
        .assert_see("<ol class=\"highlights\"")
        .assert_see_text("Pura Lempuyang")
        .assert_see_text("Climb to the famous split gate early in the morning")
        .assert_see_text("Download the itinerary (PDF)")
        .assert_see(".pdf")
        .assert_see_text("Ask about this tour")
        .text();
    assert_eq!(count(&page, "<h1"), 1);
    assert!(!page.contains("<details class=\"more\""), "the highlight text is open");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_tour_page_opens_the_same_pop_up_as_before(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    app.get(format!("/tours/{BALI}"))
        .await
        .assert_see("data-modal-open=\"enquiry\"")
        .assert_see("aria-haspopup=\"dialog\"")
        .assert_see("id=\"enquiry\" data-modal")
        .assert_see("role=\"dialog\"")
        .assert_see("aria-modal=\"true\"")
        .assert_see("aria-labelledby=\"enquiry-title\"")
        .assert_see("data-modal-close")
        .assert_see("data-modal-backdrop")
        .assert_see_text("Thank you for your interest in our tours!")
        .assert_see("https://example.com/smart-tt/whatsapp");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_tour_without_photo_pdf_or_highlights_still_looks_finished(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;
    Tour::factory()
        .state(|tour, _| {
            tour.name("Bare Tour")
                .slug("bare-tour")
                .tour_code("BARE_01")
                .days(2)
                .nights(1)
        })
        .create()
        .await?;

    let page = app
        .get("/tours/bare-tour")
        .await
        .assert_ok()
        .assert_see_text("Bare Tour")
        .assert_see_text("BARE_01")
        .assert_see_text("Ask about this tour")
        .assert_dont_see_text("Download the itinerary")
        .assert_dont_see("<ol class=\"highlights\"")
        .assert_dont_see("<img src=\"\"")
        .text();
    assert_eq!(count(&page, "<h1"), 1);
    assert!(
        page.contains("class=\"photo photo-empty\""),
        "an empty photo keeps its place"
    );

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn highlights_follow_their_order_whatever_the_order_of_creation(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;
    let tour = Tour::factory()
        .state(|tour, _| tour.name("Ordered Tour").slug("ordered-tour"))
        .create()
        .await?;
    for (place, order) in [("Third stop", 3), ("First stop", 1), ("Second stop", 2)] {
        Highlight::factory()
            .for_(Highlight::tour, &tour)
            .state(move |highlight, _| highlight.place(place).description("Text").order(order))
            .create()
            .await?;
    }

    app.get("/tours/ordered-tour")
        .await
        .assert_see_text_in_order(&["First stop", "Second stop", "Third stop"]);

    Ok(())
}

// Header and footer

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_header_names_the_site_and_has_words_not_a_burger_menu(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let page = app
        .get("/")
        .await
        .assert_see_text_in_order(&["Smart TT", "Tours", "Reviews", "Contact", "Sign in", "English"])
        .assert_see("href=\"/admin\"")
        .assert_see("href=\"/locale/ms\"")
        .assert_see("href=\"/locale/zh\"")
        .assert_see("href=\"#contact\"")
        .assert_see("href=\"/#reviews\"")
        .assert_dont_see("aria-label=\"Menu\"")
        .assert_dont_see("main-menu")
        .text();
    assert!(!page.contains("Register"));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_footer_has_the_contact_details_the_switched_on_links_and_the_demo_line(
    app: Application,
) -> laravel::Result<()> {
    first_visit(&app).await?;
    laravel::db::query!("UPDATE settings SET twitter_enable = 0")
        .update()
        .await?;

    let page = app
        .get("/")
        .await
        .assert_see("id=\"contact\"")
        .assert_see_text("+60 3-5550 0100")
        .assert_see("href=\"mailto:hello@example.com\"")
        .assert_see_text("1 Example Street")
        .assert_see("href=\"https://example.com/smart-tt/facebook\"")
        .assert_see("href=\"https://example.com/smart-tt/instagram\"")
        .assert_see("href=\"https://example.com/smart-tt/whatsapp\"")
        .assert_dont_see("smart-tt/twitter")
        .assert_see_text("Demo site. Tours are made up.")
        .assert_see_text("This is a demo.")
        .assert_see("<meta name=\"robots\" content=\"noindex")
        .text();
    assert_eq!(count(&page, "<footer"), 1);

    Ok(())
}

// What the pages must not say or load

#[laravel::test(app = app::testing::with_demo_mode)]
async fn no_public_page_names_what_the_demo_does_not_have_or_calls_another_site(
    app: Application,
) -> laravel::Result<()> {
    first_visit(&app).await?;

    for locale in ["en", "ms", "zh"] {
        let switched = app.get(format!("/locale/{locale}")).await;
        for path in ["/", "/tours/search", "/tours/search?q=zzzz", &format!("/tours/{BALI}")] {
            // Photos come from this site, whose address the pages spell out in full.
            let page = app.get(path).with_cookies_from(&switched).await.assert_ok().text();
            let page = page.replace("http://localhost/", "/");
            let lower = page.to_lowercase();

            for word in ["stripe", "algolia", "register", "ashween", "fonts.g"] {
                assert!(!lower.contains(word), "{path} in {locale} mentions {word}");
            }
            for mark in ["→", "·", "•"] {
                assert!(!page.contains(mark), "{path} in {locale} has {mark}");
            }
            for attribute in ["src=\"http", "src=\"//", "<link rel=\"stylesheet\" href=\"http"] {
                assert!(
                    !page.contains(attribute),
                    "{path} in {locale} loads {attribute}: {}",
                    &page[page.find(attribute).unwrap_or(0)..][..120.min(page.len())]
                );
            }
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn every_page_has_one_main_landmark_a_skip_link_and_labelled_inputs(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    for path in ["/", "/tours/search", &format!("/tours/{BALI}")] {
        let page = app.get(path).await.assert_ok().text();

        assert_eq!(count(&page, "<h1"), 1, "{path}");
        assert_eq!(count(&page, "<main"), 1, "{path}");
        assert!(page.contains("href=\"#main\""), "{path} has no skip link");
        for tag in tags(&page, "<input") {
            if tag.contains("type=\"hidden\"") || tag.contains("tabindex=\"-1\"") {
                continue;
            }
            let id = tag.split("id=\"").nth(1).and_then(|rest| rest.split('"').next());
            let id = id.unwrap_or_else(|| panic!("{path}: {tag} has no id"));
            assert!(
                page.contains(&format!("<label for=\"{id}\"")),
                "{path}: no label for {id}"
            );
        }
        for tag in tags(&page, "<img") {
            assert!(tag.contains("alt=\""), "{path}: {tag} has no alt");
            assert!(
                tag.contains("width=\"") && tag.contains("height=\""),
                "{path}: {tag} has no size"
            );
        }
    }

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn photos_below_the_fold_load_lazily(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    let page = app.get("/tours/search").await.assert_ok().text();
    let images = tags(&page, "<img");

    assert!(images.len() >= 6);
    assert!(images.iter().skip(2).all(|tag| tag.contains("loading=\"lazy\"")));
    assert!(!images[0].contains("loading=\"lazy\""));

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn home_and_search_still_load_when_a_visitor_has_deleted_every_tour(app: Application) -> laravel::Result<()> {
    first_visit_without_departures(&app).await?;
    laravel::db::table("tours").delete().await?;

    let page = app.get("/").await.assert_ok().assert_see_text("Where to next").text();
    assert!(!page.contains("data-board"), "no empty board");
    assert!(!page.contains("id=\"panel-link\""), "no panel without a tour");
    app.get("/tours/search")
        .await
        .assert_ok()
        .assert_see_text("No tours match");

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn the_pop_up_asks_in_plain_words(app: Application) -> laravel::Result<()> {
    first_visit(&app).await?;

    app.get(format!("/tours/{BALI}"))
        .await
        .assert_see_text("Send us a message on any of these and we will reply as soon as we can.")
        .assert_dont_see_text("social medias");

    Ok(())
}
