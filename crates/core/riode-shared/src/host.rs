// Responsibility: Host runner entry point (`devkit_run`) for running UI crates under the shared runtime.

use riode::hot_reload::builder::cargo::CargoRunner;
use riode::hot_reload::builder::BuildRunner;
use riode::hot_reload::contract::LoadedUiContract;
use riode::dev::{init_dev_logging, DevConsole};
use riode::hot_reload::{DylibReloader, HotWindowInfo};
use riode::prelude::*;
use std::ffi::{c_char, CStr};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

fn parse_c_str(ptr: *const c_char) -> Option<String> {
    if ptr.is_null() {
        return None;
    }
    // SAFETY: non-null pointers still require the host ABI contract: readable
    // memory through a terminating NUL. Copy immediately so no foreign borrow
    // escapes this call.
    unsafe { CStr::from_ptr(ptr).to_str().ok().map(str::to_owned) }
}

fn read_boot_chrome(runner: &dyn BuildRunner) -> (HotWindowInfo, String) {
    let mut loader = DylibReloader::new(runner.lib_path());
    if !loader.refresh() {
        return (HotWindowInfo::fallback(), "Aurora Hot Reload".to_string());
    }
    match LoadedUiContract::resolve(&loader) {
        Ok(contract) => (contract.window_info, contract.window_title),
        Err(err) => {
            eprintln!("riode: boot image contract invalid ({err}); using fallback chrome");
            (HotWindowInfo::fallback(), "Aurora Hot Reload".to_string())
        }
    }
}

/// The directory to watch for one example, from its cargo name.
///
/// Cargo accepts `examples/<name>.rs`, `examples/<name>/main.rs`, or any `path =`
/// in `[[example]]`. Falling back to `src/` watched the library instead of the
/// example, so editing the file on screen never triggered a reload; the package
/// root is the honest fallback, because it contains whichever shape cargo chose.
fn watch_root(root: &Path, name: &str) -> PathBuf {
    let examples = root.join("examples");
    let nested = examples.join(name);
    let flat = examples.join(format!("{name}.rs"));
    if nested.exists() {
        nested
    } else if flat.exists() {
        flat
    } else {
        root.to_path_buf()
    }
}

fn placeholder() -> impl IntoElement {
    view! {
        <g w=400.0 h=300.0>
            <text fs=16.0>"building hot-ui…"</text>
        </g>
    }
}

fn boot_log_path() -> PathBuf {
    static NEXT_LOG: AtomicU64 = AtomicU64::new(0);
    std::env::temp_dir().join(format!(
        "riode-hot-boot-{}-{}.log",
        std::process::id(),
        NEXT_LOG.fetch_add(1, Ordering::Relaxed)
    ))
}

#[no_mangle]
pub extern "Rust" fn devkit_run(
    package: *const c_char,
    example: *const c_char,
    workspace_root: *const c_char,
) {
    init_dev_logging(DevConsole::Normal);
    let (Some(package), Some(example_raw), Some(root)) = (
        parse_c_str(package),
        parse_c_str(example),
        parse_c_str(workspace_root),
    ) else {
        eprintln!("riode: devkit_run received a null or invalid UTF-8 argument");
        return;
    };
    let example = (!example_raw.is_empty()).then_some(example_raw);
    let root = PathBuf::from(root);

    let watch_dir = example
        .as_deref()
        .map(|name| watch_root(&root, name));

    let runner = CargoRunner::builder()
        .package(package)
        .maybe_example(example)
        .workspace_root(root)
        .maybe_watch_dir(watch_dir)
        .build();

    let build_log = boot_log_path();
    if let Err(tail) = runner.blocking_build(&build_log) {
        eprintln!(
            "riode: hot-reload boot build failed; log: {}",
            build_log.display()
        );
        for line in &tail {
            eprintln!("riode: hot-reload build | {line}");
        }
        drop(std::fs::remove_file(&build_log));
        std::process::exit(1);
    }
    drop(std::fs::remove_file(&build_log));

    let (info, title) = read_boot_chrome(&runner);
    App::config()
        .title(title)
        .size(info.width.max(1), info.height.max(1))
        .font("Inter", text::DEFAULT_FONT)
        .background(Color::hex(info.background))
        .backend_factory(crate::backend::create_backend)
        .hot_reload_with(runner)
        .run(placeholder);
}

#[cfg(test)]
mod tests {
    use super::{boot_log_path, parse_c_str};
    use std::ffi::CString;

    #[test]
    fn c_string_parser_rejects_null_and_copies_valid_input() {
        assert_eq!(parse_c_str(std::ptr::null()), None);
        let value = CString::new("workspace").expect("CString");
        assert_eq!(parse_c_str(value.as_ptr()), Some("workspace".to_string()));
    }

    #[test]
    fn boot_log_paths_are_unique_per_process() {
        assert_ne!(boot_log_path(), boot_log_path());
    }
}
