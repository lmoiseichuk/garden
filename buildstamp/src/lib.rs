//! garden project, Copyright (c) 2026 Leonid Moiseichuk under MIT License
//!
//! The firmware version string, composed once and the same way for every device.
//!
//! **A build script helper, not firmware.** Every device crate depends on this
//! under `[build-dependencies]`, so it is compiled for the *host* and never
//! reaches the target -- which is why it may use `std` freely even though the
//! small sensor it serves has 16 KB of flash and no allocator.
//!
//! # Why this exists at all
//!
//! `CARGO_PKG_VERSION` is a hand-bumped release number. Ten builds of one
//! evening all carry `0.14.0`, and these devices keep running whatever is in
//! flash across a reboot -- so the version on a screen or in a hello could not
//! answer the first question anybody asks after flashing: *did my image land?*
//! The commit answers it, and the commit is a thing only the build knows.
//!
//! # Why a crate rather than a copy in each `build.rs`
//!
//! Five devices print a version. Five copies of "find `.git`, run `git`, compose
//! a string" is five chances for them to disagree about the format, and a fleet
//! where the panel reads `0.14.a320944` from one node and `0.14.0+a320944` from
//! another is a fleet whose versions cannot be compared or sorted.
//!
//! # Use
//!
//! In `Cargo.toml`:
//!
//! ```toml
//! [build-dependencies]
//! buildstamp = { path = "../buildstamp" }
//! ```
//!
//! In `build.rs`:
//!
//! ```no_run
//! fn main() {
//!     buildstamp::stamp();
//! }
//! ```
//!
//! Then anywhere in the firmware, as a compile-time `&'static str`:
//!
//! ```ignore
//! let version = env!("FIRMWARE_VERSION");   // "0.14.a320944"
//! ```

use std::path::{Path, PathBuf};
use std::process::Command;

/// How much of the commit goes into the string.
///
/// Seven hex characters -- git's own default for `--short`, and enough that a
/// collision needs a repository orders of magnitude larger than this one. It is
/// deliberately a prefix of the twelve `tools/release.sh` stamps into `VERSION`,
/// so a version read off a screen matches a release record by eye.
const COMMIT_LENGTH: usize = 7;

/// What a build with no git to ask reports instead.
///
/// Not a failure. A build from an exported tarball is a legitimate build, and
/// firmware that refuses to compile outside a git checkout would be a worse
/// thing than firmware that cannot name its commit.
const UNKNOWN: &str = "unknown";

/// Emit `FIRMWARE_VERSION` for the crate whose build script called this.
///
/// The shape is `<major>.<minor>.<commit>` -- for example `0.14.a320944`.
///
/// **The patch field is deliberately gone.** It has been `0` for the life of
/// every crate here, so on a screen it spent width saying nothing while sitting
/// between the two fields that do change. The commit takes its place.
///
/// Also emits `GIT_COMMIT` on its own, for the rare caller that wants the hash
/// without the release number in front of it.
pub fn stamp() {
    let commit = commit();

    // Cargo hands a build script the version components already split, so the
    // composition needs no parsing of `CARGO_PKG_VERSION` and cannot be thrown
    // off by a pre-release suffix.
    let major = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_default();
    let minor = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_default();

    println!("cargo:rustc-env=GIT_COMMIT={commit}");
    println!("cargo:rustc-env=FIRMWARE_VERSION={major}.{minor}.{commit}");
}

/// The short commit, or [`UNKNOWN`].
fn commit() -> String {
    let Some(root) = repository_root() else {
        return UNKNOWN.to_owned();
    };

    watch_head(&root);

    // `-C` rather than trusting the working directory: a build script starts in
    // its own package directory, which is *inside* the repository here but need
    // not be if this tree is ever vendored into another one.
    let output = Command::new("git")
        .arg("-C")
        .arg(&root)
        .args(["rev-parse", &format!("--short={COMMIT_LENGTH}"), "HEAD"])
        .output();

    let Ok(output) = output else {
        return UNKNOWN.to_owned();
    };
    if !output.status.success() {
        return UNKNOWN.to_owned();
    }
    match String::from_utf8(output.stdout) {
        Ok(text) if !text.trim().is_empty() => text.trim().to_owned(),
        _ => UNKNOWN.to_owned(),
    }
}

/// Walk up from this crate's directory looking for `.git`.
///
/// Walking rather than a hardcoded `../../.git`: the device crates all sit two
/// levels down today, but `src/buildstamp` is also compiled from wherever a
/// future crate puts it, and a relative path that is right for four callers and
/// silently wrong for the fifth would produce a firmware stamped `unknown` with
/// nothing to say why.
fn repository_root() -> Option<PathBuf> {
    let start = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").ok()?);
    for directory in start.ancestors() {
        if directory.join(".git").exists() {
            return Some(directory.to_owned());
        }
    }
    None
}

/// Rebuild when the commit changes, and only then.
///
/// Two paths, because a commit and a branch switch move different files. `HEAD`
/// itself changes when the branch changes; the ref it names changes when a
/// commit lands on that branch. Watching only `HEAD` leaves the version stale
/// through a whole session of committing on one branch -- which is exactly the
/// session this feature exists for.
///
/// Emitting any `rerun-if-changed` at all also switches this crate off Cargo's
/// default, which is to rerun the build script whenever *any* file in the
/// package changes. That default would be no worse here, but being explicit
/// means the panel's build script is not silently re-running its asset
/// conversion on every source edit.
fn watch_head(root: &Path) {
    let git = root.join(".git");
    let head = git.join("HEAD");
    println!("cargo:rerun-if-changed={}", head.display());

    // `ref: refs/heads/main` on a branch; a bare hash when detached, and then
    // there is no second file to watch.
    let Ok(contents) = std::fs::read_to_string(&head) else {
        return;
    };
    let Some(reference) = contents.strip_prefix("ref: ") else {
        return;
    };
    println!("cargo:rerun-if-changed={}", git.join(reference.trim()).display());
}
