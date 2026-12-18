/// The name of this build, from git: a tag like v0.2.0, or a commit like c8abfec, with -devbuild
/// when the build had changes that were not committed
/// "unknown" when the build could not tell
pub const BUILD_ID: &str = env!("ZUGPANEL_BUILD_ID");

/// The date of this build in UTC, like 2026-12-17
pub const BUILD_DATE: &str = env!("ZUGPANEL_BUILD_DATE");
