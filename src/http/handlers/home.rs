use std::collections::HashMap;

use laravel::prelude::*;
use laravel::view::View;
use serde::Serialize;

use crate::http::handlers::departures::{self, Next};
use crate::http::handlers::tours::TourCard;
use crate::models::{Feedback, Highlight, Tour};

const PAGE: u64 = 6;

/// An approved feedback as the home page quotes it.
#[derive(Serialize)]
struct FeedbackCard {
    name: Option<String>,
    content: String,
}

pub async fn show() -> laravel::Result<View> {
    let mut tours = Vec::new();
    let mut nexts = Vec::new();
    for package in departures::next_of_each_tour(PAGE as usize).await? {
        nexts.push(Next::of(&package));
        tours.push(Tour::clone(&package.tour));
    }
    let departing = !tours.is_empty();
    if !departing {
        tours = Tour::public().limit(PAGE).get().await?;
    }

    // The board shows the first highlight of the chosen row beside its photo.
    let mut lines = HashMap::new();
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
    let ids: Vec<u64> = tours.iter().map(|tour| tour.id).collect();
    let mut tours = TourCard::from_tours(tours).await?;
    for (position, card) in tours.iter_mut().enumerate() {
        card.first_highlight = lines.remove(&ids[position]);
        card.next = nexts.get_mut(position).and_then(Option::take);
    }

    let feedbacks: Vec<FeedbackCard> = Feedback::approved()
        .get()
        .await?
        .into_iter()
        .map(|feedback| FeedbackCard {
            name: feedback.name,
            content: feedback.content,
        })
        .collect();

    Ok(view("home", data! { tours, feedbacks, departing }))
}
