// Responsibility: Executes Cargo compilation for target dynamic libraries with automatic project discovery.

use super::process::SubprocessHandle;
use super::project::ProjectLayout;
use super::{read_tail, BuildProcess, BuildRunner};
use bon::Builder;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use tracing::instrument;

#[derive(Builder)]
pub struct CargoRunner {
    pub package: String,
    pub example: Option<String>,
    pub manifest_path: Option<PathBuf>,
    #[builder(default = PathBuf::from("."))]
    pub workspace_root: PathBuf,
    pub watch_dir: Option<PathBuf>,
    pub lib_path: Option<PathBuf>,
    #[builder(default)]
    pub extra_args: Vec<String>,
    #[builder(default)]
    pub extra_env: Vec<(String, String)>,
}

impl CargoRunner {
    /// Detects whether the host process is running in debug or release mode.
    fn current_profile() -> &'static str {
        ProjectLayout::current_profile()
    }

    /// Automatically discovers package, manifest, watch directory, and target directory.
    ///
    /// A thin projection of [`ProjectLayout::auto_detect`], so the layout logic —
    /// and the paths it derives — exist once.
    pub fn auto_detect() -> Self {
        let layout = ProjectLayout::auto_detect();
        Self {
            package: layout.package,
            example: layout.example,
            manifest_path: Some(layout.manifest_path),
            workspace_root: layout.workspace_root,
            watch_dir: Some(layout.watch_dir),
            lib_path: Some(layout.lib_path),
            extra_args: Vec::new(),
            extra_env: Vec::new(),
        }
    }

    fn build_command(&self) -> Command {
        let profile = Self::current_profile();
        let mut cmd = Command::new("cargo");
        cmd.arg("build")
            .arg("--color")
            .arg("always")
            .arg("--lib")
            .arg("--profile")
            .arg(profile)
            .arg("--manifest-path")
            .arg(self.manifest_path());

        for arg in &self.extra_args {
            cmd.arg(arg);
        }

        super::set_prefer_dynamic(&mut cmd);

        if let Some(example) = &self.example {
            cmd.env("RIODE_HOT_EXAMPLE", example);
        }

        for (k, v) in &self.extra_env {
            cmd.env(k, v);
        }

        cmd
    }
}


impl BuildRunner for CargoRunner {
    #[instrument(skip_all, fields(pkg = %self.package, %reason))]
    fn spawn_build(&self, log_file: &Path, reason: &str) -> std::io::Result<Box<dyn BuildProcess>> {
        let log = std::fs::File::create(log_file)?;
        let child = self
            .build_command()
            .current_dir(&self.workspace_root)
            .stdout(Stdio::null())
            .stderr(log)
            .spawn()?;

        Ok(Box::new(SubprocessHandle::new(child)))
    }

    #[instrument(skip_all, fields(pkg = %self.package, log = %log_path.display()))]
    fn blocking_build(&self, log_path: &Path) -> Result<(), Vec<String>> {
        let mut command = self.build_command();
        command
            .current_dir(&self.workspace_root)
            .stdout(Stdio::null());
        let status = run_logged(&mut command, log_path).map_err(|e| vec![e.to_string()])?;
        if status.success() {
            Ok(())
        } else {
            Err(read_tail(log_path, 20))
        }
    }

    fn lib_path(&self) -> PathBuf {
        self.lib_path
            .clone()
            .unwrap_or_else(|| ProjectLayout::auto_detect().lib_path)
    }

    fn watch_dir(&self) -> PathBuf {
        self.watch_dir.clone().unwrap_or_else(|| {
            let src = self.workspace_root.join("src");
            if src.exists() {
                src
            } else {
                self.workspace_root.clone()
            }
        })
    }

    fn manifest_path(&self) -> PathBuf {
        self.manifest_path
            .clone()
            .unwrap_or_else(|| self.workspace_root.join("Cargo.toml"))
    }

    fn workspace_root(&self) -> PathBuf {
        self.workspace_root.clone()
    }

    fn target_id(&self) -> &str {
        &self.package
    }
}

fn run_logged(command: &mut Command, log_path: &Path) -> std::io::Result<ExitStatus> {
    let log_file = std::fs::File::create(log_path)?;
    let mut child = command.stderr(log_file).spawn()?;
    child.wait()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocking_build_captures_stderr_without_a_pipe() {
        let log_path = std::env::temp_dir().join(format!(
            "riode-cargo-log-test-{}-{}.log",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let mut command = Command::new("sh");
        command.args(["-c", "printf 'build failed\\n' >&2; exit 1"]);
        let status = run_logged(&mut command, &log_path).expect("spawn shell");
        assert!(!status.success());
        assert_eq!(read_tail(&log_path, 20), vec!["build failed"]);
        std::fs::remove_file(log_path).expect("remove test log");
    }
}
