use halogen::form::{Form, TextInput, Textarea};
use halogen::table::{Table, TextColumn};

use laravel::db::Builder;

use crate::models::{Highlight, HighlightPolicy, User};

/// Highlights are edited inside their tour's form, which needs a resource to write them with. It has no
/// place in the sidebar.
#[halogen::resource(
    model = Highlight,
    policy = HighlightPolicy,
    navigation = false,
    record_title_attribute = Highlight::place
)]
impl halogen::ResourceHooks for HighlightResource {
    fn query(query: Builder<Highlight>, user: Option<&User>, _: &()) -> Builder<Highlight> {
        Highlight::reachable_by(query, user)
    }

    fn form(form: Form<Highlight>) -> Form<Highlight> {
        form.components((
            TextInput::new(Highlight::place).required().max_length(255),
            Textarea::new(Highlight::description).required().max_length(5000),
        ))
    }

    fn table(table: Table<Highlight>) -> Table<Highlight> {
        table.columns((TextColumn::new(Highlight::place).searchable(),))
    }
}
