// Single responsibility: Stamp the revision, the tree state and the toolchain this binary was built
// from, so a run recorded without a runner can still say what produced its numbers.
//
// The bench normally records through `riode-bench run`, and the runner queries git at launch. A
// workload started by hand has no runner, and the question its run has to answer is the same one:
// *which build measured this*. Asking git when the process exits would answer a different question —
// the state of the checkout *now*, which for the case hand runs exist for (a stale binary, a tree
// that moved on) is not the state the numbers came from. A build-time stamp is the only claim that
// survives that, so it is the one recorded.
//
// Stale stamps are the cost, and they are the honest kind: a sha frozen at build time names the build,
// and a source change that does not rebuild leaves it naming the older build — which is what it was.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    // A stamp nobody asked for must not silently become "unknown": an image built outside a checkout
    // (a packaged source drop) says so, and the field is present either way.
    let sha = capture(&["rev-parse", "HEAD"]).unwrap_or_else(|| "unknown".to_owned());
    // `--porcelain` prints nothing on a clean tree, which is the only reading that means clean.
    let dirty = command(&["status", "--porcelain"])
        .map(|status| !status.trim().is_empty())
        .unwrap_or(false);
    println!("cargo:rustc-env=RIODE_BUILD_SHA={sha}");
    println!("cargo:rustc-env=RIODE_BUILD_DIRTY={dirty}");
    // `TARGET` is what cargo is compiling for; `rustc -vV` is the compiler's own identity, and both
    // belong to the image rather than to whatever machine it is later run on.
    let target = std::env::var("TARGET").unwrap_or_else(|_| "unknown".to_owned());
    println!("cargo:rustc-env=RIODE_BUILD_TARGET={target}");
    let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".to_owned());
    let version = command_through(&rustc, &["-vV"]).unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=RIODE_BUILD_RUSTC={}", version.trim_end());
}

fn capture(args: &[&str]) -> Option<String> {
    command(args).map(|text| text.trim_end().to_owned())
}

fn command(args: &[&str]) -> Option<String> {
    command_through("git", args)
}

fn command_through(program: &str, args: &[&str]) -> Option<String> {
    let output = std::process::Command::new(program).args(args).output().ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}
