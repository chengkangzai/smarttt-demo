use std::fs;
use std::path::{Path, PathBuf};

use app::models::{Feedback, Highlight, Setting, Tour};
use laravel::model::update;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn stored_files(disk: &laravel::storage::Disk) -> laravel::Result<usize> {
    let files: Vec<String> = disk.all_files("").try_collect().await?;

    Ok(files.len())
}

/// A copy of the sample content in a scratch directory, so a test can break it.
fn copy_of_export(name: &str) -> PathBuf {
    fn copy_dir(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy_dir(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }

    let dir = std::env::temp_dir().join(format!("content-import-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    copy_dir(Path::new("database/demo"), &dir);

    dir
}

async fn assert_nothing_written(disk: &laravel::storage::Disk) -> laravel::Result<()> {
    assert_eq!(Tour::query().count().await?, 0);
    assert_eq!(Highlight::query().count().await?, 0);
    assert_eq!(Feedback::query().count().await?, 0);
    assert_eq!(Setting::query().count().await?, 0);
    assert_eq!(stored_files(disk).await?, 0);

    Ok(())
}

#[laravel::test]
async fn the_content_is_imported_with_its_ids_and_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    app.command("content:import")
        .await
        .assert_successful()
        .assert_output_contains("Tours: 10 imported, 0 skipped")
        .assert_output_contains("Highlights: 53 imported (0 deleted), 0 skipped")
        .assert_output_contains("Feedback: 7 imported, 0 skipped")
        .assert_output_contains("Files: 20 uploaded, 0 kept");

    assert_eq!(Tour::query().count().await?, 10);
    assert_eq!(Highlight::query().count().await?, 53);
    assert_eq!(Feedback::query().count().await?, 7);
    assert_eq!(Feedback::approved().count().await?, 5);
    assert_eq!(stored_files(&disk).await?, 20);

    let bali = Tour::find_or_fail(1).await?;
    assert_eq!(bali.slug, "bali-temples-and-rice-terraces");
    assert_eq!(bali.tour_code, "DEMO_BALI_GATE");
    assert_eq!(bali.countries.0, vec!["Indonesia".to_string()]);
    assert_eq!(bali.thumbnail_path.as_deref(), Some("photos/bali-gate.jpg"));
    assert_eq!(bali.created_at.to_string(), "2026-11-02T09:00:00Z");
    disk.assert_exists("photos/bali-gate.jpg").await;
    disk.assert_exists("itineraries/bali-temples-and-rice-terraces.pdf")
        .await;

    let setting = Setting::current().await?;
    assert_eq!(setting.site_name, "Smart TT");
    assert_eq!(setting.company_phone, "+60 3-5550 0100");
    assert_eq!(setting.company_email, "hello@example.com");
    assert_eq!(setting.default_language, "en");
    assert!(setting.multi_language_enable);
    assert!(setting.instagram_enable && setting.whatsapp_enable);
    assert_eq!(setting.whatsapp_link, "https://example.com/smart-tt/whatsapp");

    Ok(())
}

/// A deleted highlight keeps its date, and an entry of the export that is switched off stays off.
#[laravel::test]
async fn deleted_highlights_and_switched_off_links_stay_that_way(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    let dir = copy_of_export("deleted-highlight");
    let json_path = dir.join("content.json");
    let mut content: Value = serde_json::from_slice(&fs::read(&json_path).unwrap()).unwrap();
    content["tours"][0]["highlights"][0]["deleted_at"] = "2026-11-03 09:00:00".into();
    content["settings"]["facebook_enable"] = false.into();
    content["settings"]["company_address"] = Value::Null;
    fs::write(&json_path, serde_json::to_vec(&content).unwrap()).unwrap();

    app.command_args(["content:import", "--path", dir.to_str().unwrap()])
        .await
        .assert_successful()
        .assert_output_contains("Highlights: 53 imported (1 deleted), 0 skipped");

    let deleted = Highlight::query()
        .filter(Highlight::deleted_at.is_not_null())
        .count()
        .await?;
    assert_eq!(deleted, 1);
    let setting = Setting::current().await?;
    assert!(!setting.facebook_enable);
    assert_eq!(setting.company_address, None);
    fs::remove_dir_all(dir).unwrap();

    Ok(())
}

#[laravel::test]
async fn importing_twice_adds_nothing_and_keeps_edits(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    app.command("content:import").await.assert_successful();

    let mut tour = Tour::find_or_fail(1).await?;
    update!(tour {
        name: "Edited by an admin"
    })
    .await?;
    let mut feedback = Feedback::find_or_fail(1).await?;
    update!(feedback { is_listed: true }).await?;
    let mut setting = Setting::current().await?;
    update!(setting { site_name: "Renamed" }).await?;

    app.command("content:import")
        .await
        .assert_successful()
        .assert_output_contains("Tours: 0 imported, 10 skipped")
        .assert_output_contains("Highlights: 0 imported (0 deleted), 53 skipped")
        .assert_output_contains("Feedback: 0 imported, 7 skipped")
        .assert_output_contains("Files: 0 uploaded, 20 kept");

    assert_eq!(Tour::query().count().await?, 10);
    assert_eq!(Highlight::query().count().await?, 53);
    assert_eq!(Feedback::query().count().await?, 7);
    assert_eq!(Setting::query().count().await?, 1);
    assert_eq!(stored_files(&disk).await?, 20);
    assert_eq!(Tour::find_or_fail(1).await?.name, "Edited by an admin");
    assert!(Feedback::find_or_fail(1).await?.is_listed);
    assert_eq!(Setting::current().await?.site_name, "Renamed");

    Ok(())
}

#[laravel::test]
async fn a_missing_file_stops_the_import_before_anything_is_written(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    let dir = copy_of_export("missing-file");
    fs::remove_file(dir.join("itineraries/paris-classics.pdf")).unwrap();

    app.command_args(["content:import", "--path", dir.to_str().unwrap()])
        .await
        .assert_failed()
        .assert_error_output_contains("itineraries/paris-classics.pdf");

    assert_nothing_written(&disk).await?;
    fs::remove_dir_all(dir).unwrap();

    Ok(())
}

#[laravel::test]
async fn paths_that_leave_the_directory_are_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    for unsafe_path in ["../content.json", "/etc/hosts", "tours/../../content.json"] {
        let dir = copy_of_export("unsafe-path");
        let json_path = dir.join("content.json");
        let mut content: Value = serde_json::from_slice(&fs::read(&json_path).unwrap()).unwrap();
        content["tours"][0]["thumbnail_path"] = unsafe_path.into();
        fs::write(&json_path, serde_json::to_vec(&content).unwrap()).unwrap();

        app.command_args(["content:import", "--path", dir.to_str().unwrap()])
            .await
            .assert_failed()
            .assert_error_output_contains(unsafe_path);

        assert_nothing_written(&disk).await?;
        fs::remove_dir_all(dir).unwrap();
    }

    Ok(())
}

#[laravel::test]
async fn a_failure_after_some_rows_rolls_back_every_row(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    // Tours and highlights are written before the bad feedback row is reached.
    let dir = copy_of_export("bad-timestamp");
    let json_path = dir.join("content.json");
    let mut content: Value = serde_json::from_slice(&fs::read(&json_path).unwrap()).unwrap();
    content["feedback"][1]["created_at"] = "not a date".into();
    fs::write(&json_path, serde_json::to_vec(&content).unwrap()).unwrap();

    app.command_args(["content:import", "--path", dir.to_str().unwrap()])
        .await
        .assert_failed()
        .assert_error_output_contains("not a date");

    assert_eq!(Tour::query().count().await?, 0);
    assert_eq!(Highlight::query().count().await?, 0);
    assert_eq!(Feedback::query().count().await?, 0);
    assert_eq!(Setting::query().count().await?, 0);
    fs::remove_dir_all(dir).unwrap();

    Ok(())
}

#[laravel::test]
async fn the_import_gives_category_names_and_the_four_tour_settings(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;

    app.command("content:import").await.assert_successful();
    app.command("content:import").await.assert_successful();

    let categories =
        laravel::db::query!("SELECT category, COUNT(*) AS total FROM tours GROUP BY category ORDER BY category")
            .select()
            .await?
            .into_iter()
            .map(|row| Ok((row.try_get::<String>("category")?, row.try_get::<i64>("total")?)))
            .collect::<laravel::Result<Vec<_>>>()?;
    assert_eq!(
        categories,
        [
            ("Asia".to_string(), 1),
            ("Europe".to_string(), 5),
            ("Southeast Asia".to_string(), 4)
        ]
    );

    let row = laravel::db::query!(
        "SELECT tour_categories, default_tour_days, default_tour_nights, default_tour_active FROM settings"
    )
    .select_one()
    .await?
    .expect("the settings row");
    assert_eq!(
        serde_json::from_str::<Vec<String>>(&row.try_get::<String>("tour_categories")?).unwrap(),
        ["Asia", "Southeast Asia", "Europe"]
    );
    assert_eq!(row.try_get::<i64>("default_tour_days")?, 3);
    assert_eq!(row.try_get::<i64>("default_tour_nights")?, 2);
    assert_eq!(row.try_get::<i64>("default_tour_active")?, 1);

    Ok(())
}
