use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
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
            table.timestamps();
        })
        .await
}
