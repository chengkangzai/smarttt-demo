use halogen::Icon;
use halogen::action::{ActionGroup, Actions, BulkActions, DeleteAction, DeleteBulkAction, RestoreAction, ViewAction};
use halogen::entries::{IconEntry, ImageEntry, Infolist, TextEntry};
use halogen::form::{FileUpload, Form, FormData, TextInput, Textarea};
use halogen::table::{IconColumn, SortDirection, Table, TernaryFilter, TextColumn, TrashedFilter};

use crate::admin::actions::{Approve, ApproveSelected, Unapprove, UnapproveSelected};
use crate::config::Features;
use crate::demo::limits;
use crate::models::{Feedback, FeedbackPolicy, User};

/// What visitors wrote, which an admin reads, approves for the home page or deletes.
#[halogen::resource(
    model = Feedback,
    policy = FeedbackPolicy,
    plural_model_label = "Feedback",
    slug = "feedback",
    navigation_icon = Icon::MessageSquare,
    record_title_attribute = Feedback::id,
    soft_deletes = Feedback::deleted_at,
    without_edit_page
)]
impl halogen::ResourceHooks for FeedbackResource {
    fn form(form: Form<Feedback>) -> Form<Feedback> {
        form.components((
            TextInput::new(Feedback::name).max_length(255),
            Textarea::new(Feedback::content).required().max_length(5000),
            FileUpload::new(Feedback::images)
                .visible_for(limits::may_upload)
                .image()
                .accepted_file_types(Feedback::IMAGE_TYPES)
                .max_size(Feedback::MAX_IMAGE_KILOBYTES as u32)
                .max_files(Feedback::MAX_IMAGES as u32)
                .disk("public")
                .directory("feedback"),
        ))
    }

    fn record_title(feedback: &Feedback) -> String {
        feedback.name.clone().unwrap_or_else(|| "Anonymous".into())
    }

    /// An entry an admin adds waits for approval like any other, whatever the request says.
    async fn mutate_before_create(
        data: &mut FormData<Feedback>,
        _input: &Self::Input,
        _user: &User,
    ) -> laravel::Result<()> {
        data.insert(Feedback::is_listed, false);
        if Features::demo() {
            data.insert(Feedback::images, Vec::<String>::new());
        }
        Ok(())
    }

    fn infolist(infolist: Infolist<Feedback>) -> Infolist<Feedback> {
        infolist.components((
            TextEntry::new(Feedback::name).placeholder("Anonymous"),
            IconEntry::new(Feedback::is_listed).label("Approved").boolean(),
            TextEntry::new(Feedback::created_at).label("Sent").date_time(),
            TextEntry::new(Feedback::content).column_span_full(),
            ImageEntry::new(Feedback::images)
                .alt("Photo from the visitor")
                .disk("public")
                .size(160)
                .placeholder("No images")
                .column_span_full(),
        ))
    }

    fn table(table: Table<Feedback>) -> Table<Feedback> {
        table
            .columns((
                TextColumn::new(Feedback::name).placeholder("Anonymous").searchable(),
                TextColumn::new(Feedback::content).limit(80).searchable(),
                IconColumn::new(Feedback::is_listed).label("Approved").boolean(),
                TextColumn::new(Feedback::created_at)
                    .label("Sent")
                    .date_time()
                    .sortable(),
            ))
            .default_sort(Feedback::created_at, SortDirection::Desc)
            .filters((
                TernaryFilter::new(Feedback::is_listed)
                    .label("Approved")
                    .true_label("Approved")
                    .false_label("Waiting"),
                TrashedFilter::new().label("Deleted feedback"),
            ))
    }

    fn toolbar_actions(actions: BulkActions<Self>) -> BulkActions<Self> {
        actions
            .add::<ApproveSelected>()
            .add::<UnapproveSelected>()
            .add::<DeleteBulkAction>()
    }

    /// So an admin can decide while reading.
    fn view_header_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.add::<Approve>().add::<Unapprove>().add::<DeleteAction>()
    }

    fn record_actions(actions: Actions<Self>) -> Actions<Self> {
        actions.group(
            ActionGroup::new()
                .add::<ViewAction>()
                .add::<Approve>()
                .add::<Unapprove>()
                .add::<DeleteAction>()
                .add::<RestoreAction>(),
        )
    }
}
