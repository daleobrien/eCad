//! eCad's Linux jobs, which our own machines on AWS run for each push to main
//! and each pull request. `.github/workflows/build.yml` still builds the web
//! app too, until both have agreed for a while, and is the only one with a Mac,
//! where it packs the app for main.
//!
//! They are the core tests on x86 and ARM, and `make web`. This is a workspace
//! of its own, on stable Rust. `build.yml` also puts the Linux and Mac packages
//! (`make linux`, `make macos`) of each push to main on the GitHub release
//! `latest`, and the web app at ecad.do.id.au.

use std::process::ExitCode;

use pipeline_api::*;

/// The crates that build without a GUI.
const CORE: &str = "-p ecad-core -p ecad-api -p ecad-server -p ecad-eval -p ecad-library";

fn main() -> ExitCode {
    Pipelines::new().add("ecad-ci", ci).write()
}

fn ci(p: &Pipeline) {
    p.on_push(["main"]).on_pull_request();
    // Only the newest push of a branch is worth checking.
    let newest = Concurrency::group("ecad-ci").per_branch();
    p.concurrency(newest.cancel_in_progress());
    let ecad = p.source("ecad");

    core_tests(p, &ecad, "core-x86", Arch::X86_64);
    core_tests(p, &ecad, "core-arm", Arch::Aarch64);
    web_page(p, &ecad);
}

fn core_tests(p: &Pipeline, ecad: &Source, name: &str, arch: Arch) {
    let job = p.job(name, Machine::linux(arch).cpus(4).memory_gib(8));
    job.description("Test the crates without a GUI");
    rust(&job, ecad);
    job.run("test", &format!("cargo test --locked {CORE}"));
    let clippy = format!("cargo clippy --locked {CORE} --all-targets -- -D warnings");
    job.run("clippy", &clippy);
}

fn web_page(p: &Pipeline, ecad: &Source) {
    // As much memory as GitHub's runners have.
    let machine = Machine::linux(Arch::X86_64).cpus(4).memory_gib(16);
    let job = p.job("web", machine.disk_gib(20));
    job.description("Build eCad for the browser");
    rust(&job, ecad);
    // The Makefile installs wasm-bindgen if it isn't there, which takes over a
    // minute, so it goes in a folder that is kept.
    job.cache("tools", kept().home_path("tools"));
    job.run(
        "build",
        r#"CARGO_INSTALL_ROOT="$HOME/tools" PATH="$HOME/tools/bin:$PATH" make web"#,
    );
    job.directory("page", "ecad/build/web");
}

/// What every job that compiles eCad needs.
fn rust(job: &Job, ecad: &Source) {
    job.input(ecad, "ecad").working_directory("ecad");
    job.toolchain_file("ecad/rust-toolchain.toml");
    // Each takes a few minutes, so one that takes this long is stuck.
    job.timeout(minutes(30));
    job.cache(
        "cargo",
        kept()
            .home_path(".cargo/registry")
            .workspace_path("ecad/target"),
    );
}

/// A cache that starts afresh when the dependencies or the compiler change.
fn kept() -> DependencyCache {
    DependencyCache::new()
        .key_file("ecad/Cargo.lock")
        .key_file("ecad/rust-toolchain.toml")
}
