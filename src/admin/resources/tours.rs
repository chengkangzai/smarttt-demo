use halogen::Icon;
use std::collections::HashMap;

use halogen::action::{
    ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, EditAction, RestoreAction, RestoreBulkAction,
    ViewAction,
};
use halogen::entries::{IconEntry, ImageEntry, Infolist, RepeatableEntry, TextEntry};
use halogen::form::{
    Derive, FileUpload, Form, FormData, Repeater, Section, Select, Tab, Tabs, TagsInput, TextInput, Textarea, Toggle,
};
use halogen::table::{
    DateFilter, IconColumn, ImageColumn, SelectFilter, Table, TernaryFilter, TextColumn, TrashedFilter,
};
use laravel::context;
use laravel::db::Builder;
use laravel::storage;
use laravel::validation::Rule;

use crate::config::Features;
use crate::demo::limits;
use crate::models::{Highlight, Package, Setting, Tour, TourPolicy, User};

/// Lowercase words joined by single dashes, the only slugs that make a clean `/tours/{slug}` address.
const SLUG: &str = r"^[a-z0-9]+(?:-[a-z0-9]+)*$";

/// The categories whose name holds `search`, in the order the settings list them. Settings are read on every
/// request, so a category an admin has just added is offered at once.
async fn categories_matching(search: String) -> laravel::Result<Vec<(String, String)>> {
    let search = search.to_lowercase();

    Ok(Setting::current()
        .await?
        .tour_categories
        .0
        .into_iter()
        .filter(|name| name.to_lowercase().contains(&search))
        .map(|name| (name.clone(), name))
        .collect())
}

/// The label of a category a tour may be filed under: one in the settings, or one that a tour already
/// holds, so that a tour whose category has since left the list can still be opened and saved.
async fn category_label(name: String) -> laravel::Result<Option<String>> {
    let listed = Setting::current().await?.tour_categories.0.contains(&name);
    let held = !listed && Tour::query().filter(Tour::category.eq(name.as_str())).exists().await?;

    Ok((listed || held).then_some(name))
}

/// The categories the filter offers: the settings' list, then any other that a tour holds.
async fn filter_categories() -> laravel::Result<Vec<(String, String)>> {
    let mut categories = Setting::current().await?.tour_categories.0;
    for held in Tour::query()
        .unordered()
        .distinct()
        .order_by(Tour::category)
        .pluck(Tour::category)
        .await?
    {
        if !categories.contains(&held) {
            categories.push(held);
        }
    }

    Ok(categories.into_iter().map(|name| (name.clone(), name)).collect())
}

/// A link to each tour's itinerary, by tour id, for the view page. Halogen shows the HTML of a loaded entry as it
/// is, so the address is escaped here.
async fn itinerary_links(ids: Vec<u64>) -> laravel::Result<HashMap<u64, String>> {
    let disk = storage::disk("public")?;
    let mut links = HashMap::new();
    for tour in Tour::query().filter(Tour::id.is_in(ids)).get().await? {
        if let Some(path) = tour.itinerary_path {
            let url = disk.url(&path).await?.replace('&', "&amp;").replace('"', "&quot;");
            links.insert(tour.id, format!(r#"<a href="{url}">Open the PDF</a>"#));
        }
    }

    Ok(links)
}

/// The days, nights and active state a new tour starts with, which the panel's middleware has read from the
/// settings for this request.
pub fn tour_defaults() -> (u32, u32, bool) {
    context::get("tour_defaults").unwrap_or((3, 4, true))
}

/// The tours the public site shows, kept by the admins.
#[halogen::resource(
    model = Tour,
    policy = TourPolicy,
    navigation_icon = Icon::MapPin,
    record_title_attribute = Tour::name,
    soft_deletes = Tour::deleted_at
)]
impl halogen::ResourceHooks for TourResource {
    fn query(query: Builder<Tour>, user: Option<&User>, _: &()) -> Builder<Tour> {
        Tour::reachable_by(query, user)
    }

    fn form(form: Form<Tour>) -> Form<Tour> {
        form.components((Tabs::new()
            .tab(
                Tab::new("Tour details").schema((
                    TextInput::new(Tour::name).required().max_length(255),
                    TextInput::new(Tour::slug)
                        .derive_from(Tour::name, Derive::Slug)
                        .required()
                        .max_length(255)
                        .regex(SLUG)
                        // `/tours/search` is the search page, so no tour may take that address.
                        .rule(Rule::not_one_of(["search"]))
                        .unique(),
                    TextInput::new(Tour::tour_code).required().max_length(255),
                    Select::new(Tour::category)
                        .required()
                        .search_results_with(categories_matching)
                        .option_label_with(category_label),
                    TextInput::new(Tour::days)
                        .required()
                        .min_value(0)
                        .default_with(|_: &User| tour_defaults().0),
                    TextInput::new(Tour::nights)
                        .required()
                        .min_value(0)
                        .default_with(|_: &User| tour_defaults().1),
                    Toggle::new(Tour::is_active).default_with(|_: &User| tour_defaults().2),
                    TagsInput::new(Tour::countries).required().min_items(1),
                    FileUpload::new(Tour::thumbnail_path)
                        .label("Photo")
                        .required()
                        .visible_for(limits::may_upload)
                        .image()
                        .accepted_file_types(["image/jpeg", "image/png", "image/webp"])
                        .max_size(5 * 1024)
                        .disk("public")
                        .directory("tours/thumbnails"),
                    FileUpload::new(Tour::itinerary_path)
                        .label("Itinerary")
                        .required()
                        .visible_for(limits::may_upload)
                        .accepted_file_types(["application/pdf"])
                        .max_size(10 * 1024)
                        .disk("public")
                        .directory("tours/itineraries")
                        .downloadable(),
                )),
            )
            .tab(
                Tab::new("Highlights").schema((Repeater::has_many(Tour::live_highlights)
                    .label("Highlights")
                    .schema(|highlight: Form<Highlight>| {
                        highlight.components((
                            TextInput::new(Highlight::place).required().max_length(255),
                            Textarea::new(Highlight::description).required().max_length(5000),
                        ))
                    })
                    .item_label(Highlight::place)
                    .order_column(Highlight::order)
                    .reorderable_with_buttons()
                    .collapsible()
                    .add_action_label("Add a highlight"),)),
            ),))
    }

    /// A tour whose packages are not all in the trash stays, since its departures are on sale. The screen still offers
    /// Delete, so that a click says to make the tour inactive instead. Without `AGENCY_FEATURES` there are no packages,
    /// and no query asks.
    async fn before_delete(tour: &Tour, _user: &User) -> laravel::Result<()> {
        if Features::agency()
            && Package::query()
                .filter(Package::tour_id.eq(tour.id) & Package::deleted_at.is_null())
                .exists()
                .await?
        {
            return Err(laravel::abort_with(
                409,
                "This tour has packages, so it can't be deleted. Make it inactive instead.",
            ));
        }

        Ok(())
    }

    /// A tour made in the demo can't have files of its own, so it takes a sample tour's.
    async fn mutate_before_create(
        data: &mut FormData<Tour>,
        _input: &Self::Input,
        _user: &User,
    ) -> laravel::Result<()> {
        if Features::demo() {
            let (photo, itinerary) = limits::sample_files().await?;
            data.insert(Tour::thumbnail_path, Some(photo));
            data.insert(Tour::itinerary_path, Some(itinerary));
        }

        Ok(())
    }

    fn infolist(infolist: Infolist<Tour>) -> Infolist<Tour> {
        infolist.components((
            Section::new("Tour").columns(2).schema((
                TextEntry::new(Tour::name),
                TextEntry::new(Tour::slug),
                TextEntry::new(Tour::tour_code).label("Tour code"),
                TextEntry::new(Tour::category).badge(),
                TextEntry::new(Tour::days),
                TextEntry::new(Tour::nights),
                IconEntry::new(Tour::is_active).label("Active").boolean(),
                TextEntry::new(Tour::countries).badge(),
                TextEntry::new(Tour::created_at).label("Created").date_time(),
            )),
            Section::new("Files").columns(2).schema((
                ImageEntry::new(Tour::thumbnail_path)
                    .label("Photo")
                    .alt("Tour photo")
                    .disk("public")
                    .size(160),
                TextEntry::loaded("itinerary", |tour: &Tour| tour.id, itinerary_links)
                    .label("Itinerary")
                    .html()
                    .placeholder("No itinerary"),
            )),
            RepeatableEntry::relationship(Tour::live_highlights)
                .label("Highlights")
                .schema((
                    TextEntry::new(Highlight::place),
                    TextEntry::new(Highlight::description).column_span_full(),
                ))
                .column_span_full(),
        ))
    }

    fn table(table: Table<Tour>) -> Table<Tour> {
        table
            .columns((
                ImageColumn::new(Tour::thumbnail_path)
                    .label("Photo")
                    .alt("Tour photo")
                    .disk("public")
                    .square(),
                TextColumn::new(Tour::name).searchable(),
                TextColumn::new(Tour::tour_code).label("Code").searchable(),
                TextColumn::new(Tour::category).badge().searchable().sortable(),
                TextColumn::new(Tour::days).sortable(),
                TextColumn::new(Tour::nights).sortable(),
                IconColumn::new(Tour::is_active).label("Active").boolean(),
            ))
            .filters((
                SelectFilter::new(Tour::category).options_with(|_: User| filter_categories()),
                DateFilter::new(Tour::created_at).label("Created"),
                TernaryFilter::new(Tour::is_active).label("Active"),
                TrashedFilter::new().label("Deleted tours"),
            ))
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<EditAction>()
                .add::<DeleteAction>()
                .add::<RestoreAction>(),
        )
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions.add::<DeleteBulkAction>().add::<RestoreBulkAction>()
    }
}
