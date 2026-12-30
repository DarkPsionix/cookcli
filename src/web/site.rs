//! The name of the site, in its header, its footer and its page titles.

use std::sync::OnceLock;

/// Names the site from the environment, for containers.
pub const SITE_NAME_ENV: &str = "COOK_SITE_NAME";

const DEFAULT_NAME: &str = "Cook";

static NAME: OnceLock<String> = OnceLock::new();

/// Names the site for the life of the process: `flag`, else `COOK_SITE_NAME`, else "Cook".
/// A blank name counts as none.
pub fn set_name(flag: Option<&str>) {
    let name = [flag.map(str::to_string), std::env::var(SITE_NAME_ENV).ok()]
        .into_iter()
        .flatten()
        .map(|name| name.trim().to_string())
        .find(|name| !name.is_empty())
        .unwrap_or_else(|| DEFAULT_NAME.to_string());
    let _ = NAME.set(name);
}

pub fn name() -> &'static str {
    NAME.get().map_or(DEFAULT_NAME, String::as_str)
}
