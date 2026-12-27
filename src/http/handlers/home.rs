use std::collections::HashMap;

use laravel::db;
use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::config::Features;
use crate::http::handlers::departures::{self, Next};
use crate::http::handlers::tours::{TourCard, public_url};
use crate::http::look;
use crate::models::{Feedback, Highlight, Tour};

const PAGE: u64 = 6;

/// An approved feedback with what the cards and the pop-up need.
#[derive(Serialize)]
struct FeedbackCard {
    id: u64,
    name: Option<String>,
    content: String,
    initials: String,
    image_urls: Vec<String>,
}

impl FeedbackCard {
    async fn from_feedback(feedback: Feedback) -> laravel::Result<FeedbackCard> {
        let mut image_urls = Vec::with_capacity(feedback.images.0.len());
        for path in &feedback.images.0 {
            image_urls.extend(public_url(Some(path)).await?);
        }

        let initials = feedback
            .name
            .iter()
            .flat_map(|name| name.split_whitespace())
            .filter_map(|word| word.chars().next())
            .take(2)
            .flat_map(char::to_uppercase)
            .collect::<String>();

        Ok(FeedbackCard {
            id: feedback.id,
            initials: if initials.is_empty() { "?".into() } else { initials },
            name: feedback.name,
            content: feedback.content,
            image_urls,
        })
    }
}

#[laravel::query]
pub struct Featured {
    tours: Option<String>,
}

pub async fn show(Query(featured): Query<Featured>) -> laravel::Result<View> {
    let demo = Features::demo();
    // The demo's board shows six tours and sends the rest to the search.
    let shown = featured
        .tours
        .and_then(|tours| tours.parse::<u64>().ok())
        .filter(|_| !demo)
        .unwrap_or(PAGE)
        .clamp(PAGE, 600);

    let mut departing = false;
    let mut more_url = None;
    let mut tours = Vec::new();
    let mut nexts = Vec::new();
    if demo {
        for package in departures::next_of_each_tour(PAGE as usize).await? {
            nexts.push(Next::of(&package));
            tours.push(Tour::clone(&package.tour));
        }
        departing = !tours.is_empty();
    }
    if !departing {
        tours = Tour::public().limit(shown + 1).get().await?;
        more_url = (tours.len() as u64 > shown && !demo).then(|| format!("/?tours={}", shown + PAGE));
        tours.truncate(shown as usize);
    }

    // The demo's board shows the first highlight of the chosen row beside its photo.
    let mut lines = HashMap::new();
    if demo {
        let rows = Highlight::query()
            .filter(
                Highlight::tour_id.is_in(tours.iter().map(|tour| tour.id).collect::<Vec<_>>())
                    & Highlight::deleted_at.is_null(),
            )
            .order_by(Highlight::tour_id)
            .order_by(Highlight::order)
            .order_by(Highlight::id)
            .get()
            .await?;
        for highlight in rows {
            lines.entry(highlight.tour_id).or_insert(highlight.description);
        }
    }
    let ids: Vec<u64> = tours.iter().map(|tour| tour.id).collect();
    let mut tours = TourCard::from_tours(tours).await?;
    for (position, card) in tours.iter_mut().enumerate() {
        card.first_highlight = lines.remove(&ids[position]);
        card.next = nexts.get_mut(position).and_then(Option::take);
    }

    let hero = Tour::public()
        .filter(Tour::thumbnail_path.is_not_null())
        .unordered()
        .order_by(db::random())
        .first()
        .await?;
    let hero_url = match hero {
        Some(tour) => public_url(tour.thumbnail_path.as_deref()).await?,
        None => None,
    };

    let mut feedbacks = Vec::new();
    for feedback in Feedback::approved().get().await? {
        feedbacks.push(FeedbackCard::from_feedback(feedback).await?);
    }

    Ok(view(
        look::template("home"),
        data! { tours, more_url, hero_url, feedbacks, departing },
    ))
}
