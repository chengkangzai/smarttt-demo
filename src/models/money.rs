use std::fmt;

/// An amount of ringgit, held as whole sen. It is the only type that reads what an admin types and prints what a
/// visitor sees, so no price is ever a float.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Money(u32);

/// Why a text is not a price.
#[derive(Debug, PartialEq, Eq)]
pub enum MoneyError {
    Negative,
    NotAnAmount,
    TooManyDecimals,
    TooLarge,
}

impl fmt::Display for MoneyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Negative => "A price can't be negative.",
            Self::NotAnAmount => "Enter an amount such as 2180 or 2,180.50.",
            Self::TooManyDecimals => "Use at most two decimals.",
            Self::TooLarge => "A price can't be more than RM 1,000,000.",
        })
    }
}

impl std::error::Error for MoneyError {}

impl Money {
    /// The most a price may be, in sen.
    pub const MAX_SEN: u32 = 100_000_000;

    pub const fn from_sen(sen: u32) -> Self {
        Self(sen)
    }

    pub const fn sen(self) -> u32 {
        self.0
    }

    /// The sum of the amounts, or `None` when it does not fit: a total never wraps around.
    pub fn sum(amounts: impl IntoIterator<Item = Money>) -> Option<Money> {
        amounts
            .into_iter()
            .try_fold(0_u32, |total, amount| total.checked_add(amount.0))
            .map(Self)
    }

    /// What is left after `other`, and nothing when `other` is more: a balance never goes below zero.
    pub const fn minus(self, other: Money) -> Money {
        Self(self.0.saturating_sub(other.0))
    }

    /// The amount `count` times over, or `None` when it does not fit.
    pub fn times(self, count: u32) -> Option<Money> {
        self.0.checked_mul(count).map(Self)
    }

    /// Reads an amount such as `2180`, `2,180.50` or `RM 2,180`. Commas may only group the thousands.
    pub fn parse(text: &str) -> Result<Self, MoneyError> {
        let text = text.trim();
        let text = match text.get(..2) {
            Some(prefix) if prefix.eq_ignore_ascii_case("rm") => text[2..].trim_start(),
            _ => text,
        };
        if text.starts_with('-') {
            return Err(MoneyError::Negative);
        }

        let (whole, decimals) = match text.split_once('.') {
            Some((whole, decimals)) => (whole, Some(decimals)),
            None => (text, None),
        };
        if decimals.is_some_and(|decimals| !decimals.bytes().all(|byte| byte.is_ascii_digit())) {
            return Err(MoneyError::NotAnAmount);
        }
        if decimals.is_some_and(|decimals| decimals.len() > 2) {
            return Err(MoneyError::TooManyDecimals);
        }
        if decimals.is_some_and(str::is_empty) || !is_whole(whole) {
            return Err(MoneyError::NotAnAmount);
        }

        let digits: String = whole.chars().filter(|&digit| digit != ',').collect();
        let ringgit: u64 = digits.parse().map_err(|_| MoneyError::TooLarge)?;
        let cents: u64 = format!("{:0<2}", decimals.unwrap_or("")).parse().unwrap_or_default();

        match ringgit.checked_mul(100).map(|sen| sen + cents) {
            Some(sen) if sen <= u64::from(Self::MAX_SEN) => Ok(Self(sen as u32)),
            _ => Err(MoneyError::TooLarge),
        }
    }
}

/// Digits alone, or digits grouped by commas in threes.
fn is_whole(text: &str) -> bool {
    let mut groups = text.split(',');
    let first = groups.next().unwrap_or_default();
    let grouped = groups.clone().next().is_some();

    first.bytes().all(|byte| byte.is_ascii_digit())
        && !first.is_empty()
        && (!grouped || first.len() <= 3)
        && groups.all(|group| group.len() == 3 && group.bytes().all(|byte| byte.is_ascii_digit()))
}

impl fmt::Display for Money {
    /// "RM 2,180", with sen only when there are any.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (ringgit, sen) = (self.0 / 100, self.0 % 100);
        let digits = ringgit.to_string();
        let mut grouped = String::new();
        for (place, digit) in digits.chars().enumerate() {
            if place > 0 && (digits.len() - place) % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(digit);
        }

        match sen {
            0 => write!(f, "RM {grouped}"),
            sen => write!(f, "RM {grouped}.{sen:02}"),
        }
    }
}

/// What the panel's price inputs do with an amount, in one place so that the packages and the flights agree. The input
/// shows ringgit and the column holds sen. An amount that is not a price stays as text, which the rule below refuses
/// with the reason.
pub mod input {
    use laravel::validation::{Field, RuleError, ValidationRule};
    use serde_json::Value;

    use super::Money;

    /// The sen that an input's value stands for: what a number input submits, or what an admin typed as text.
    fn typed(value: &Value) -> Option<String> {
        match value {
            Value::Number(number) => Some(number.to_string()),
            Value::String(text) => Some(text.clone()),
            _ => None,
        }
    }

    /// Turns what an admin submitted into whole sen, or into text that [`IsAPrice`] refuses.
    pub fn to_sen(value: Value) -> Value {
        match typed(&value) {
            Some(text) => match Money::parse(&text) {
                Ok(money) => Value::from(money.sen()),
                Err(_) => Value::String(text),
            },
            None => value,
        }
    }

    /// Turns the stored sen into what the input shows: ringgit, with sen only when there are any.
    pub fn to_ringgit(value: Value) -> Value {
        let Some(sen) = value.as_u64() else { return value };
        let text = format!("{}.{:02}", sen / 100, sen % 100);

        serde_json::from_str(text.trim_end_matches('0').trim_end_matches('.')).unwrap_or(value)
    }

    /// Refuses an amount that [`to_sen`] left as text, and says why.
    pub struct IsAPrice;

    impl ValidationRule for IsAPrice {
        async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
            match field.value.and_then(|value| value.as_str()) {
                Some(text) => match Money::parse(text) {
                    Ok(_) => Ok(()),
                    Err(error) => Err(RuleError::invalid(error.to_string())),
                },
                None => Ok(()),
            }
        }
    }
}
