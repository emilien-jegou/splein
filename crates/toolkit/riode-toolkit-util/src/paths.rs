// Responsibility: XDG base directories, namespaced per shell id.

/// The XDG dirs a shell uses, derived from one shell id (`rio-shell`).
///
/// `data()`/`state()`/`cache()` follow the XDG base dir spec: `$XDG_*_HOME`
/// when set, otherwise `$HOME/.local/{share,state}` and `~/.cache`, with the
/// shell id appended so multiple shells never share files. Directories are
/// created lazily by the caller via [`ShellPaths::ensure`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellPaths {
    shell_id: String,
    home: Option<String>,
    data_home_env: Option<String>,
    state_home_env: Option<String>,
    cache_home_env: Option<String>,
    config_home_env: Option<String>,
}

/// Explicit xdg homes, for tests and for a caller that knows better than the environment.
///
/// A record rather than five positional values: every field is an `Option<String>`
/// that means the same thing, so a swap compiled and produced paths that looked
/// plausible while pointing at the wrong directory.
#[derive(Clone, Debug, Default)]
pub struct HomeOverrides {
    /// `$HOME`, or `None` for no directories at all.
    pub home: Option<String>,
    /// `$XDG_DATA_HOME`.
    pub data_home: Option<String>,
    /// `$XDG_STATE_HOME`.
    pub state_home: Option<String>,
    /// `$XDG_CACHE_HOME`.
    pub cache_home: Option<String>,
    /// `$XDG_CONFIG_HOME` — invisible to [`ShellPaths::from_env`]'s argument list, so it
    /// exists here as well as on the record it builds.
    pub config_home: Option<String>,
}

impl ShellPaths {
    /// Reads the environment (prod).
    pub fn from_env(shell_id: &str) -> Self {
        let env = |key: &str| std::env::var(key).ok().filter(|v| !v.is_empty());
        Self {
            shell_id: shell_id.to_string(),
            home: env("HOME"),
            data_home_env: env("XDG_DATA_HOME"),
            state_home_env: env("XDG_STATE_HOME"),
            cache_home_env: env("XDG_CACHE_HOME"),
            config_home_env: env("XDG_CONFIG_HOME"),
        }
    }

    /// Builds from explicit homes (tests; `None` homes mean no dirs).
    pub fn from_homes(shell_id: &str, overrides: HomeOverrides) -> Self {
        let keep = |value: Option<String>| value.filter(|v| !v.is_empty());
        Self {
            shell_id: shell_id.to_string(),
            home: keep(overrides.home),
            data_home_env: keep(overrides.data_home),
            state_home_env: keep(overrides.state_home),
            cache_home_env: keep(overrides.cache_home),
            config_home_env: keep(overrides.config_home),
        }
    }

    /// `~/.local/share/<shell-id>` (or `$XDG_DATA_HOME/<shell-id>`).
    pub fn data(&self) -> Option<std::path::PathBuf> {
        self.under(self.data_home_env.clone(), ".local/share")
    }

    /// `~/.local/state/<shell-id>` (or `$XDG_STATE_HOME/<shell-id>`).
    pub fn state(&self) -> Option<std::path::PathBuf> {
        self.under(self.state_home_env.clone(), ".local/state")
    }

    /// `~/.cache/<shell-id>` (or `$XDG_CACHE_HOME/<shell-id>`).
    pub fn cache(&self) -> Option<std::path::PathBuf> {
        self.under(self.cache_home_env.clone(), ".cache")
    }

    /// `~/.config/<shell-id>` (or `$XDG_CONFIG_HOME/<shell-id>`).
    pub fn config(&self) -> Option<std::path::PathBuf> {
        self.under(self.config_home_env.clone(), ".config")
    }

    fn under(&self, xdg_home: Option<String>, default: &str) -> Option<std::path::PathBuf> {
        let base = xdg_home.or_else(|| {
            self.home
                .as_ref()
                .map(|home| format!("{home}/{default}"))
        })?;
        Some(std::path::PathBuf::from(base).join(&self.shell_id))
    }

    /// Creates every resolved directory. Returns how many were created.
    pub fn ensure(&self) -> usize {
        [self.data(), self.state(), self.cache(), self.config()]
            .iter()
            .flatten()
            .filter(|path| std::fs::create_dir_all(path).is_ok())
            .count()
    }
}

/// A fresh `use_paths()` for a shell id.
pub fn use_paths(shell_id: &str) -> ShellPaths {
    ShellPaths::from_env(shell_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xdg_env_homes_win_over_the_default_layout() {
        let paths = ShellPaths::from_homes(
            "rio-shell",
            HomeOverrides {
                home: Some("/home/em".into()),
                data_home: Some("/xdg/data".into()),
                state_home: Some("/xdg/state".into()),
                cache_home: Some("/xdg/cache".into()),
                ..Default::default()
            },
        );
        assert_eq!(paths.data(), Some("/xdg/data/rio-shell".into()));
        assert_eq!(paths.state(), Some("/xdg/state/rio-shell".into()));
        assert_eq!(paths.cache(), Some("/xdg/cache/rio-shell".into()));
    }

    #[test]
    fn without_env_the_default_layout_is_used() {
        let paths = ShellPaths::from_homes(
            "rio-shell",
            HomeOverrides {
                home: Some("/home/em".into()),
                ..Default::default()
            },
        );
        assert_eq!(paths.data(), Some("/home/em/.local/share/rio-shell".into()));
        assert_eq!(paths.state(), Some("/home/em/.local/state/rio-shell".into()));
        assert_eq!(paths.cache(), Some("/home/em/.cache/rio-shell".into()));
    }

    #[test]
    fn no_home_means_no_dirs() {
        let paths = ShellPaths::from_homes("rio-shell", HomeOverrides::default());
        assert_eq!(paths.data(), None);
        assert_eq!(paths.cache(), None);
    }

    #[test]
    fn empty_env_values_are_treated_as_unset() {
        let paths = ShellPaths::from_homes(
            "rio-shell",
            HomeOverrides {
                home: Some("/home/em".into()),
                data_home: Some(String::new()),
                ..Default::default()
            },
        );
        assert_eq!(paths.data(), Some("/home/em/.local/share/rio-shell".into()));
    }
}
