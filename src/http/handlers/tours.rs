use std::collections::BTreeSet;

use laravel::db::{self, col};
use laravel::head::{self, Head};
use laravel::lang;
use laravel::prelude::*;
use laravel::storage;
use laravel::view::View;
use serde::Serialize;

use crate::config::Features;
use crate::http::handlers::departures::{self, Next};
use crate::http::look;
use crate::models::Tour;

/// A tour with its photo resolved to a URL, as the home and search pages list it.
#[derive(Serialize)]
pub struct TourCard {
    name: String,
    slug: String,
    tour_code: String,
    countries: Vec<String>,
    days: u32,
    thumbnail_url: Option<String>,
    /// What the demo's board shows beside the photo; filled only where a page asks for it.
    pub first_highlight: Option<String>,
    /// The date and the lowest price of the next open departure, which the demo's pages ask for.
    pub next: Option<Next>,
}

impl TourCard {
    pub async fn from_tours(tours: Vec<Tour>) -> laravel::Result<Vec<TourCard>> {
        let mut cards = Vec::with_capacity(tours.len());
        for tour in tours {
            let thumbnail_url = public_url(tour.thumbnail_path.as_deref()).await?;
            cards.push(TourCard {
                name: tour.name,
                slug: tour.slug,
                tour_code: tour.tour_code,
                countries: tour.countries.0,
                days: tour.days,
                thumbnail_url,
                first_highlight: None,
                next: None,
            });
        }

        Ok(cards)
    }
}

pub async fn public_url(path: Option<&str>) -> laravel::Result<Option<String>> {
    match path {
        Some(path) => Ok(Some(storage::disk("public")?.url(path).await?)),
        None => Ok(None),
    }
}

const PAGE: u64 = 6;

#[laravel::query]
pub struct Search {
    #[default]
    q: String,
    #[default]
    category: String,
    limit: Option<String>,
}

pub async fn index(Query(search): Query<Search>) -> laravel::Result<View> {
    let limit = search
        .limit
        .and_then(|limit| limit.parse::<u64>().ok())
        .unwrap_or(PAGE)
        .clamp(PAGE, 600);

    let mut query = Tour::public();
    if !search.q.is_empty() {
        query = query.filter(matching(&search.q));
    }
    if !search.category.is_empty() {
        query = query.filter(Tour::category.eq(search.category.as_str()));
    }
    let total = query.clone().count().await?;
    let mut tours = query.limit(limit + 1).get().await?;
    let more_limit = (tours.len() as u64 > limit).then_some(limit + PAGE);
    tours.truncate(limit as usize);
    let ids: Vec<u64> = tours.iter().map(|tour| tour.id).collect();
    let mut tours = TourCard::from_tours(tours).await?;
    if Features::demo() {
        let mut next = departures::next_of(ids.clone()).await?;
        for (card, id) in tours.iter_mut().zip(ids) {
            card.next = next.remove(&id).as_ref().and_then(Next::of);
        }
    }

    let categories: BTreeSet<String> = Tour::public()
        .unordered()
        .pluck(Tour::category)
        .await?
        .into_iter()
        .collect();

    head::merge(Head::new().exact_title(lang::get!("Search")));

    Ok(view(
        look::template("tours.index"),
        data! { total, tours, categories, more_limit, q => search.q, category => search.category },
    ))
}

fn matching(q: &str) -> db::Condition {
    let pattern = format!(
        "%{}%",
        q.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
            .to_lowercase()
    );
    let highlight = col("highlights.tour_id").eq(col("tours.id"))
        & col("highlights.deleted_at").is_null()
        & db::any([
            col("highlights.place").contains(q),
            col("highlights.description").contains(q),
        ]);

    db::any([
        col("tours.name").contains(q),
        col("tours.tour_code").contains(q),
        col("tours.category").contains(q),
        db::raw!("lower(cast(tours.countries as char)) like {pattern}").into(),
        db::exists(db::table("highlights").filter(highlight)),
    ])
}

pub async fn show(Params(slug): Params<String>) -> laravel::Result<View> {
    let tour = Tour::public()
        .filter(Tour::slug.eq(slug.as_str()))
        .first()
        .await?
        .or_abort(404)?;
    let highlights = tour.visible_highlights().get().await?;
    let thumbnail_url = public_url(tour.thumbnail_path.as_deref()).await?;
    let itinerary_url = public_url(tour.itinerary_path.as_deref()).await?;
    let departures = match Features::demo() {
        true => departures::of_tour(&tour).await?,
        false => Vec::new(),
    };

    head::merge(Head::new().exact_title(&tour.name));

    Ok(view(
        look::template("tours.show"),
        data! { tour, highlights, thumbnail_url, itinerary_url, departures },
    ))
}
