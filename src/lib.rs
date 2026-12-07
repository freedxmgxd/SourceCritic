pub mod api;
pub mod db;
pub mod engine;
pub mod platforms;
pub mod site;

/// Canonical public site origin (no trailing slash). Single source for absolute URLs.
pub const SITE_URL: &str = "https://sourcecritic.com";
