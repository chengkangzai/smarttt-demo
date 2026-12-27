use laravel::db::Transaction;

/// The old site stored a tour's category as its position in the settings list. The list now holds the names and
/// tours store the name. An existing settings row gets the list and the defaults the old site was running with.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        r#"UPDATE settings SET
            tour_categories = '["Asia","Exotic","Europe","Southeast Asia"]',
            default_tour_days = 3,
            default_tour_nights = 4,
            default_tour_active = TRUE"#,
    )
    .statement()
    .await?;

    // Deleted tours are rows too, so they are renamed as well. Any other value is already a name.
    tx.query(
        "UPDATE tours SET category = CASE category
            WHEN '0' THEN 'Asia'
            WHEN '1' THEN 'Exotic'
            WHEN '2' THEN 'Europe'
            WHEN '3' THEN 'Southeast Asia'
         END
         WHERE category IN ('0', '1', '2', '3')",
    )
    .statement()
    .await?;

    Ok(())
}
