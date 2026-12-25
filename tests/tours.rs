use app::models::{Highlight, Tour};
use laravel::testing::prelude::*;

#[laravel::test]
async fn public_tours_hide_inactive_and_deleted_tours(_app: Application) -> laravel::Result<()> {
    let shown = Tour::factory().create().await?;
    let inactive = Tour::factory().inactive().create().await?;
    let deleted = Tour::factory().deleted().create().await?;
    let also_shown = Tour::factory().create().await?;

    let ids: Vec<u64> = Tour::public().get().await?.iter().map(|tour| tour.id).collect();

    assert_eq!(ids, vec![shown.id, also_shown.id]);
    assert!(!ids.contains(&inactive.id));
    assert!(!ids.contains(&deleted.id));

    Ok(())
}

#[laravel::test]
async fn highlights_follow_their_order_and_skip_deleted_ones(_app: Application) -> laravel::Result<()> {
    let tour = Tour::factory().create().await?;
    let other = Tour::factory().create().await?;

    for (place, order) in [("Third", 3), ("First", 1), ("Second", 2)] {
        Highlight::factory()
            .for_(Highlight::tour, &tour)
            .state(move |highlight, _| highlight.place(place).order(order))
            .create()
            .await?;
    }
    Highlight::factory()
        .for_(Highlight::tour, &tour)
        .deleted()
        .state(|highlight, _| highlight.place("Gone").order(0))
        .create()
        .await?;
    Highlight::factory()
        .for_(Highlight::tour, &other)
        .state(|highlight, _| highlight.place("Elsewhere").order(1))
        .create()
        .await?;

    let places: Vec<String> = tour
        .visible_highlights()
        .get()
        .await?
        .into_iter()
        .map(|highlight| highlight.place)
        .collect();

    assert_eq!(places, ["First", "Second", "Third"]);

    Ok(())
}
