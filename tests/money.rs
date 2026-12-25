//! Money is whole sen in an integer. One type reads what an admin types and prints what a visitor sees.

use app::models::Money;

fn sen(text: &str) -> u32 {
    Money::parse(text)
        .unwrap_or_else(|error| panic!("{text:?}: {error}"))
        .sen()
}

#[test]
fn it_reads_what_an_admin_types() {
    assert_eq!(sen("2180"), 218_000);
    assert_eq!(sen("2,180.50"), 218_050);
    assert_eq!(sen(" 2180.5 "), 218_050);
    assert_eq!(sen("0.05"), 5);
    assert_eq!(sen("1,000,000"), 100_000_000);
    assert_eq!(sen("RM 2,180"), 218_000);
    assert_eq!(sen("rm2180.00"), 218_000);
}

#[test]
fn it_refuses_what_is_not_money() {
    for text in [
        "",
        " ",
        "RM",
        "-1",
        "-0.50",
        "+5",
        "abc",
        "12abc",
        "1.234",
        "2180.505",
        "1,80",
        "1,2345",
        ",180",
        "2,18",
        "1..5",
        "2180.",
        ".5",
        "1e3",
        "1 000",
        "NaN",
        "inf",
        "1,000,000.01",
        "99999999999999999999",
    ] {
        assert!(Money::parse(text).is_err(), "{text:?} should be refused");
    }
}

#[test]
fn it_says_why_it_refuses() {
    let why = |text: &str| Money::parse(text).unwrap_err().to_string();

    assert!(why("-5").contains("negative"), "{}", why("-5"));
    assert!(why("1.234").contains("two decimals"), "{}", why("1.234"));
    assert!(why("2000000").contains("1,000,000"), "{}", why("2000000"));
    assert!(why("abc").contains("amount"), "{}", why("abc"));
}

#[test]
fn it_prints_sen_only_when_there_are_any() {
    assert_eq!(Money::from_sen(218_000).to_string(), "RM 2,180");
    assert_eq!(Money::from_sen(218_050).to_string(), "RM 2,180.50");
    assert_eq!(Money::from_sen(218_005).to_string(), "RM 2,180.05");
    assert_eq!(Money::from_sen(5).to_string(), "RM 0.05");
    assert_eq!(Money::from_sen(0).to_string(), "RM 0");
    assert_eq!(Money::from_sen(100_000_000).to_string(), "RM 1,000,000");
    assert_eq!(Money::from_sen(99_900).to_string(), "RM 999");
}

#[test]
fn what_it_prints_it_reads_back() {
    for sen in [0, 5, 99, 100, 99_999, 218_050, 100_000_000] {
        let money = Money::from_sen(sen);
        assert_eq!(Money::parse(&money.to_string()).unwrap(), money);
    }
}
