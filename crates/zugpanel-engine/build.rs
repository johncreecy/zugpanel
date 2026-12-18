use std::env;
use std::process::Command;

// What a build that knows nothing about itself says
const NOT_KNOWN: &str = "unknown";

// Gives the engine the name of this build, to show on the debug tile
//
// The id is the git tag when the build is of a tag, like v0.2.0
// Otherwise it is the tag and the commit, or just the commit while there is no tag yet, and -devbuild
// is added when there are changes that are not committed
// A script that builds somewhere git cannot look, like the Pi build in a container, sets
// ZUGPANEL_BUILD_ID and ZUGPANEL_BUILD_TIME itself
fn main() {
    println!("cargo:rerun-if-env-changed=ZUGPANEL_BUILD_ID");
    println!("cargo:rerun-if-env-changed=ZUGPANEL_BUILD_TIME");
    // a new commit or another branch changes these
    println!("cargo:rerun-if-changed=../../.git/HEAD");
    println!("cargo:rerun-if-changed=../../.git/refs");

    let build_id = setting("ZUGPANEL_BUILD_ID").or_else(git_description);
    let build_time = setting("ZUGPANEL_BUILD_TIME").or_else(now);

    println!(
        "cargo:rustc-env=ZUGPANEL_BUILD_ID={}",
        build_id.as_deref().unwrap_or(NOT_KNOWN)
    );
    println!(
        "cargo:rustc-env=ZUGPANEL_BUILD_TIME={}",
        build_time.as_deref().unwrap_or(NOT_KNOWN)
    );
}

// An environment variable, when it has something in it
fn setting(name: &str) -> Option<String> {
    let value = env::var(name).ok()?;
    let value = value.trim();

    if value.is_empty() {
        None
    } else {
        Some(value.to_string())
    }
}

fn git_description() -> Option<String> {
    output_of(Command::new("git").args(["describe", "--tags", "--always", "--dirty=-devbuild"]))
}

// The date and time of now in Eastern Time, like 2026-12-17 09:03 EST
// EST in winter and EDT in summer, whatever time zone the building machine is set to
fn now() -> Option<String> {
    output_of(
        Command::new("date")
            .env("TZ", "America/New_York")
            .arg("+%Y-%m-%d %H:%M %Z"),
    )
}

// What a command prints, when it worked and printed something
fn output_of(command: &mut Command) -> Option<String> {
    let output = command.output().ok()?;
    if !output.status.success() {
        return None;
    }

    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();

    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}
