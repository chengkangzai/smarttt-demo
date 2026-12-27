use crate::config::Features;

/// The one place that decides which set of public templates a page uses: the demo's own, or Ashween's.
pub fn template(name: &str) -> String {
    if Features::demo() {
        format!("smarttt.{name}")
    } else {
        name.to_string()
    }
}

/// The layout the pages that extend one use, such as the error pages.
pub fn layout() -> &'static str {
    if Features::demo() {
        "smarttt.layout"
    } else {
        "layouts.app"
    }
}
