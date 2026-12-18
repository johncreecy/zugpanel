/// The name of this build, from git: a tag like v0.2.0, or a commit like c8abfec, with -devbuild
/// when the build had changes that were not committed
/// "unknown" when the build could not tell
pub const BUILD_ID: &str = env!("ZUGPANEL_BUILD_ID");

/// The date and time of this build in Eastern Time, like 2026-12-17 09:03 EST
pub const BUILD_TIME: &str = env!("ZUGPANEL_BUILD_TIME");
