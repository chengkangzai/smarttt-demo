//! `demo:reset` puts the sample content back, in one transaction, and refuses before it touches anything
//! unless the site is the demo.

use std::fs;
use std::path::{Path, PathBuf};

use app::models::{Feedback, Highlight, Role, Setting, Tour, User};
use laravel::db;
use laravel::model::update;
use laravel::storage;
use laravel::stream::TryStreamExt;
use laravel::testing::prelude::*;
use serde_json::Value;

async fn stored_files(disk: &laravel::storage::Disk) -> laravel::Result<usize> {
    let files: Vec<String> = disk.all_files("").try_collect().await?;

    Ok(files.len())
}

async fn resets() -> laravel::Result<u64> {
    db::table("demo_resets").count().await
}

/// A copy of the sample content in a scratch directory, so a test can break it.
fn copy_of_demo(name: &str) -> PathBuf {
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

    let dir = std::env::temp_dir().join(format!("demo-reset-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    copy_dir(Path::new("database/demo"), &dir);

    dir
}

async fn rows() -> laravel::Result<serde_json::Value> {
    let tours = Tour::query().order_by(Tour::id).get().await?;
    let highlights = Highlight::query().order_by(Highlight::id).get().await?;
    let feedback = Feedback::query().order_by(Feedback::id).get().await?;
    let users: Vec<_> = User::query()
        .order_by(User::email)
        .get()
        .await?
        .into_iter()
        .map(|user| (user.name, user.email, user.role))
        .collect();

    // The settings row gets a new id and clock time each time, and the content has no other row that does.
    let mut setting = serde_json::to_value(Setting::current().await?)?;
    for key in ["id", "created_at", "updated_at"] {
        setting.as_object_mut().unwrap().remove(key);
    }

    Ok(serde_json::json!({
        "tours": tours,
        "highlights": highlights,
        "feedback": feedback,
        "setting": setting,
        "users": users,
    }))
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn it_loads_the_sample_content_with_its_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    app.command("demo:reset").await.assert_successful();

    assert_eq!(Tour::query().count().await?, 10);
    for tour in Tour::query().get().await? {
        let highlights = tour.visible_highlights().count().await?;
        assert!(
            (4..=6).contains(&highlights),
            "{} has {highlights} highlights",
            tour.name
        );
        assert!((4..=10).contains(&tour.days));
        assert!(tour.is_visible());
        disk.assert_exists(tour.thumbnail_path.as_deref().unwrap()).await;
        let pdf = disk.get(tour.itinerary_path.as_deref().unwrap()).await?;
        assert!(pdf.starts_with(b"%PDF"), "{} has no PDF", tour.name);
        assert!(pdf.len() < 200 * 1024);
    }
    assert_eq!(Feedback::approved().count().await?, 5);
    assert_eq!(
        Feedback::query().filter(Feedback::is_listed.eq(false)).count().await?,
        2
    );
    assert_eq!(Setting::current().await?.site_name, "Smart TT");

    for role in [Role::SuperAdmin, Role::Manager, Role::Staff, Role::Customer] {
        let users = User::query().filter(User::role.eq(role)).get().await?;
        assert_eq!(users.len(), 1, "{role:?}");
        assert!(users[0].email.ends_with("@example.com"));
        assert!(users[0].email_verified_at.is_some());
    }
    assert_eq!(resets().await?, 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn running_it_twice_gives_the_same_content_and_files(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    app.command("demo:reset").await.assert_successful();
    let first = rows().await?;
    let files = stored_files(&disk).await?;

    app.command("demo:reset").await.assert_successful();

    assert_eq!(rows().await?, first);
    assert_eq!(stored_files(&disk).await?, files);
    assert_eq!(files, 20);
    assert_eq!(resets().await?, 2);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_reset_undoes_what_visitors_changed(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();

    let mut tour = Tour::find_or_fail(1).await?;
    let name = tour.name.clone();
    update!(tour {
        name: "Edited by a visitor"
    })
    .await?;
    Feedback::factory().create().await?;
    User::factory().create().await?;

    app.command("demo:reset").await.assert_successful();

    assert_eq!(Tour::find_or_fail(1).await?.name, name);
    assert_eq!(Feedback::query().count().await?, 7);
    assert_eq!(User::query().count().await?, 4);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_failure_leaves_the_old_content(app: Application) -> laravel::Result<()> {
    storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    let mut tour = Tour::find_or_fail(1).await?;
    update!(tour {
        name: "Edited by a visitor"
    })
    .await?;
    let before = rows().await?;

    // The second tour's date is bad, which the import finds after it has cleared the old rows.
    let dir = copy_of_demo("bad-date");
    let json = fs::read_to_string(dir.join("content.json")).unwrap();
    let broken = json.replacen("\"created_at\": \"2026-", "\"created_at\": \"not a date 2026-", 2);
    fs::write(dir.join("content.json"), broken).unwrap();

    app.command_args(["demo:reset", "--path", dir.to_str().unwrap()])
        .await
        .assert_failed();

    assert_eq!(rows().await?, before);
    assert_eq!(resets().await?, 1);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn a_missing_file_stops_the_reset_before_anything_is_deleted(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    let before = rows().await?;
    let files = stored_files(&disk).await?;

    let dir = copy_of_demo("missing-file");
    let content: Value = serde_json::from_slice(&fs::read(dir.join("content.json")).unwrap()).unwrap();
    let itinerary = content["tours"][0]["itinerary_path"].as_str().unwrap().to_string();
    fs::remove_file(dir.join(&itinerary)).unwrap();

    app.command_args(["demo:reset", "--path", dir.to_str().unwrap()])
        .await
        .assert_failed()
        .assert_error_output_contains(&itinerary);

    assert_eq!(rows().await?, before);
    assert_eq!(resets().await?, 1);
    assert_eq!(stored_files(&disk).await?, files);
    fs::remove_dir_all(dir).unwrap();

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn paths_that_leave_the_content_directory_are_rejected(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    app.command("demo:reset").await.assert_successful();
    let before = rows().await?;
    let files = stored_files(&disk).await?;

    for unsafe_path in ["../content.json", "/etc/hosts", "tours/../../content.json"] {
        let dir = copy_of_demo("unsafe-path");
        let json_path = dir.join("content.json");
        let mut content: Value = serde_json::from_slice(&fs::read(&json_path).unwrap()).unwrap();
        content["tours"][0]["thumbnail_path"] = unsafe_path.into();
        fs::write(&json_path, serde_json::to_vec(&content).unwrap()).unwrap();

        app.command_args(["demo:reset", "--path", dir.to_str().unwrap()])
            .await
            .assert_failed()
            .assert_error_output_contains(unsafe_path);

        assert_eq!(rows().await?, before);
        assert_eq!(stored_files(&disk).await?, files);
        fs::remove_dir_all(dir).unwrap();
    }

    Ok(())
}

#[laravel::test]
async fn it_refuses_without_demo_mode_and_deletes_nothing(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;
    Tour::factory().create().await?;
    Feedback::factory().create().await?;
    User::factory().admin().create().await?;

    app.command("demo:reset")
        .await
        .assert_failed()
        .assert_error_output_contains("DEMO_MODE");

    assert_eq!(Tour::query().count().await?, 1);
    assert_eq!(Feedback::query().count().await?, 1);
    assert_eq!(User::query().count().await?, 1);
    assert_eq!(stored_files(&disk).await?, 0);

    Ok(())
}

#[laravel::test(app = app::testing::with_demo_mode)]
async fn it_refuses_a_database_with_content_but_no_record_of_a_reset(app: Application) -> laravel::Result<()> {
    let disk = storage::fake("public")?;

    for what in ["a tour", "a feedback entry", "a user"] {
        match what {
            "a tour" => drop(Tour::factory().create().await?),
            "a feedback entry" => drop(Feedback::factory().create().await?),
            _ => drop(User::factory().create().await?),
        }
        let before = (
            Tour::query().count().await?,
            Feedback::query().count().await?,
            User::query().count().await?,
        );

        app.command("demo:reset")
            .await
            .assert_failed()
            .assert_error_output_contains("earlier demo reset");

        let after = (
            Tour::query().count().await?,
            Feedback::query().count().await?,
            User::query().count().await?,
        );
        assert_eq!(after, before, "{what}");
        assert_eq!(Setting::query().count().await?, 0, "{what}");
        assert_eq!(resets().await?, 0, "{what}");
        assert_eq!(stored_files(&disk).await?, 0, "{what}");

        db::table("tours").delete().await?;
        db::table("feedback").delete().await?;
        db::table("users").delete().await?;
    }

    Ok(())
}
