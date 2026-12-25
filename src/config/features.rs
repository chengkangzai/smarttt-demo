use laravel::config::Section;

/// The one switch of the app.
#[derive(Clone, Section)]
pub struct Features {
    /// The public demo: its sign-in buttons, limits, notices and reset. Off, the site is a normal one with Halogen's login.
    #[env("DEMO_MODE", default = false)]
    pub demo: bool,
}

impl Features {
    pub fn demo() -> bool {
        laravel::config().section::<Features>().demo
    }
}
