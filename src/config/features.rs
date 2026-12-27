use laravel::config::Section;

/// The switches that tell the sites that run this code base apart. Both are off unless set.
#[derive(Clone, Section)]
pub struct Features {
    /// Users and roles, and what comes after them in the spec.
    #[env("AGENCY_FEATURES", default = false)]
    pub agency: bool,
    /// The public demo, "Smart TT": its sign-in, limits, sample content and reset. Needs `agency`.
    #[env("DEMO_MODE", default = false)]
    pub demo: bool,
}

impl Features {
    pub fn agency() -> bool {
        laravel::config().section::<Features>().agency
    }

    pub fn demo() -> bool {
        laravel::config().section::<Features>().demo
    }
}
