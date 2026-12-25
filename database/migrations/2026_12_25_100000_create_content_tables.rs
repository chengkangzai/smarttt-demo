use laravel::db::Transaction;

/// What the public site shows: tours with their highlights, visitors' feedback, and the one settings row.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("tours", |table| {
            table.id();
            table.string("tour_code");
            table.string("name");
            table.string("slug").unique();
            table.string("category").index();
            table.integer("days").unsigned();
            table.integer("nights").unsigned();
            table.boolean("is_active").default(true);
            table.string("thumbnail_path").nullable();
            table.string("itinerary_path").nullable();
            table.json("countries");
            table.timestamps();
            table.soft_deletes();

            table.index(["is_active", "deleted_at"]);
            // The panel's tour list sorts by these.
            table.index(["days"]);
            table.index(["nights"]);
        })
        .await?;

    tx.schema()
        .create("highlights", |table| {
            table.id();
            table.foreign_id("tour_id").constrained().cascade_on_delete();
            table.string("place");
            table.text("description");
            table.integer("order").unsigned();
            table.timestamps();
            table.soft_deletes();

            table.index(["tour_id", "deleted_at", "order"]);
        })
        .await?;

    tx.schema()
        .create("feedback", |table| {
            table.id();
            table.string("name").nullable();
            table.text("content");
            table.json("images");
            table.boolean("is_listed").default(false);
            table.timestamps();
            table.soft_deletes();

            table.index(["is_listed", "deleted_at", "created_at"]);
            // The panel lists feedback newest first.
            table.index(["created_at"]);
        })
        .await?;

    tx.schema()
        .create("settings", |table| {
            table.id();
            table.string("site_name");
            table.string("company_phone");
            table.string("company_email");
            table.string("company_address").nullable();
            table.string("default_language").default("en");
            table.boolean("multi_language_enable").default(true);
            table.boolean("facebook_enable").default(false);
            table.string("facebook_link").default("");
            table.boolean("instagram_enable").default(false);
            table.string("instagram_link").default("");
            table.boolean("whatsapp_enable").default(false);
            table.string("whatsapp_link").default("");
            table.boolean("twitter_enable").default(false);
            table.string("twitter_link").default("");
            // The names a tour may be filed under, and what a new tour starts with.
            table.json("tour_categories").default("[]");
            table.integer("default_tour_days").unsigned().default(3);
            table.integer("default_tour_nights").unsigned().default(4);
            table.boolean("default_tour_active").default(true);
            // What a deposit costs for each guest, in sen: RM 200 until it is changed.
            table.integer("deposit_per_guest_sen").unsigned().default(20_000);
            table.timestamps();
        })
        .await
}
