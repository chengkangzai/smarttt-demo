//! Every word the demo's pages use exists in all three languages, and no entry is left in English or empty.

use std::collections::BTreeMap;

fn load(code: &str) -> BTreeMap<String, serde_json::Value> {
    let path = format!("{}/lang/{code}.json", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_three_languages_have_the_same_keys_and_no_empty_values() {
    let en = load("en");
    for code in ["ms", "zh"] {
        let other = load(code);
        let missing: Vec<_> = en.keys().filter(|key| !other.contains_key(*key)).collect();
        let extra: Vec<_> = other.keys().filter(|key| !en.contains_key(*key)).collect();
        assert!(missing.is_empty(), "{code} lacks {missing:?}");
        assert!(extra.is_empty(), "{code} has keys English lacks: {extra:?}");
        assert!(
            other
                .values()
                .all(|value| value.as_str().is_none_or(|text| !text.trim().is_empty())),
            "{code} has an empty value"
        );
    }
}

#[test]
fn the_demos_new_words_are_translated_not_copied() {
    let (en, ms, zh) = (load("en"), load("ms"), load("zh"));
    let words = [
        "Where to next from Kuala Lumpur?",
        "See the itinerary",
        "All tours",
        "Know where you want to go?",
        "City, country or tour code",
        "Find tours",
        "What travellers said",
        "Reviews",
        "Contact",
        "Sign in",
        "Show more tours",
        "No tours match",
        "Ask about this tour",
        "Download the itinerary (PDF)",
        "Demo site. Tours are made up.",
        "Skip to the content",
        "Send us a message on any of these and we will reply as soon as we can.",
    ];
    for word in words {
        assert!(en.contains_key(word), "en lacks {word}");
        assert_ne!(ms[word].as_str(), Some(word), "ms leaves {word} in English");
        assert_ne!(zh[word].as_str(), Some(word), "zh leaves {word} in English");
    }
}

#[test]
fn the_words_of_dates_prices_and_flights_are_translated_in_both_languages() {
    let (en, ms, zh) = (load("en"), load("ms"), load("zh"));
    let words = [
        "Next departures from Kuala Lumpur",
        "Departures",
        "from :price",
        "No departures are open for this tour right now. Use Ask about this tour and we will tell you when the next one is planned.",
        ":number, :from :departs to :to :arrives",
        ":day :month",
        ":day :month :year",
    ];
    for word in words {
        assert!(en.contains_key(word), "en lacks {word}");
        for (code, other) in [("ms", &ms), ("zh", &zh)] {
            let text = other[word].as_str().unwrap();
            assert!(
                code == "ms" && matches!(word, ":day :month" | ":day :month :year") || text != word,
                "{code} leaves {word} in English"
            );
            // A placeholder that a translation drops would print as nothing.
            for placeholder in word
                .split(|c: char| !(c.is_alphanumeric() || c == ':'))
                .filter(|w| w.starts_with(':') && w.len() > 1)
            {
                assert!(text.contains(placeholder), "{code} lost {placeholder} of {word}");
            }
        }
    }

    // Each month has a name in each language, and Chinese and Malay name them their own way.
    for (month, malay) in [
        ("Mar", "Mac"),
        ("May", "Mei"),
        ("Aug", "Ogo"),
        ("Oct", "Okt"),
        ("Dec", "Dis"),
    ] {
        assert_eq!(ms[month].as_str(), Some(malay));
    }
    for (number, month) in [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ]
    .iter()
    .enumerate()
    {
        assert_eq!(zh[*month].as_str(), Some(format!("{}月", number + 1).as_str()));
        assert!(ms.contains_key(*month));
    }
}
