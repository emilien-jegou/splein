// Responsibility: Desktop entry types and the freedesktop .desktop parser.

/// One action inside a desktop entry (`[Desktop Action new-window]`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesktopAction {
    /// The action id, e.g. `new-private-window`.
    pub id: String,
    /// The user-visible name.
    pub name: String,
    /// The Exec line for this action.
    pub exec: String,
    /// The icon name for this action, if any.
    pub icon: Option<String>,
}

/// One parsed application entry — quickshell's `DesktopEntry`, as data.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppEntry {
    /// The entry id: the file stem (`firefox.desktop` → `firefox`).
    pub id: String,
    /// The (localized, best-effort) display name.
    pub name: String,
    /// FreeDesktop icon name.
    pub icon: String,
    /// The raw Exec line.
    pub exec: String,
    /// The TryExec binary, when the entry declares one.
    pub try_exec: Option<String>,
    /// Whether the entry must be hidden from launchers.
    pub no_display: bool,
    /// `Hidden=true` in the entry — not an application at all.
    pub hidden: bool,
    /// Whether the entry runs in a terminal.
    pub run_in_terminal: bool,
    /// Categories (for launcher grouping).
    pub categories: Vec<String>,
    /// The declared desktop actions.
    pub actions: Vec<DesktopAction>,
    /// Path of the .desktop file this was parsed from.
    pub path: std::path::PathBuf,
}

impl AppEntry {
    /// Whether the entry is launchable (has an Exec and is not hidden).
    pub fn is_launchable(&self) -> bool {
        !self.exec.is_empty() && !self.no_display && !self.hidden
    }

    /// Expands the Exec line's field codes the launcher way: `%%` → `%`,
    /// `%f/%F/%u/%U` → one argv entry per file argument (quoted or not —
    /// a quoted code still ends its token there), everything else dropped.
    /// Returns the argv for the command.
    pub fn argv(&self, args: &[String]) -> Vec<String> {
        expand_exec(&self.exec, args)
    }

    /// The Exec line of one action, expanded the same way.
    pub fn action_argv(&self, action_id: &str, args: &[String]) -> Option<Vec<String>> {
        let action = self.actions.iter().find(|a| a.id == action_id)?;
        Some(expand_exec(&action.exec, args))
    }
}

/// Expands an Exec line into argv, per the desktop entry spec's field codes.
///
/// Arguments may be quoted with `"` or `'`; inside single quotes everything is
/// literal — no field codes, no backslash escapes, no splits.
pub fn expand_exec(exec: &str, args: &[String]) -> Vec<String> {
    let mut argv = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut in_single_quotes = false;
    let mut chars = exec.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' if !in_quotes => in_single_quotes = !in_single_quotes,
            // A single quote inside double quotes is literal, not a toggle.
            '\'' => current.push('\''),
            // Everything inside single quotes is literal, including the quote
            // characters a doubled `''` would still terminate — the spec's
            // single-quoted region has no escapes at all.
            c if in_single_quotes => current.push(c),
            ' ' if !in_quotes => {
                if !current.is_empty() {
                    argv.push(std::mem::take(&mut current));
                }
            }
            '"' => in_quotes = !in_quotes,
            '\\' => {
                if let Some(&next) = chars.peek() {
                    if next == '"' || next == '\\' || next == '`' || next == '$' {
                        current.push(chars.next().expect("peeked"));
                    }
                }
            }
            '%' => match chars.next() {
                Some('%') => current.push('%'),
                // %f/%F/%u/%U splice file arguments into argv, one entry per
                // file — the token accumulated so far is flushed first, or a
                // quoted code (`"--file=%u"`) would splice the args in and
                // then push the prefix again as a duplicate argument.
                Some('f') | Some('F') | Some('u') | Some('U') => {
                    if !current.is_empty() {
                        argv.push(std::mem::take(&mut current));
                    }
                    argv.extend(args.iter().cloned());
                }
                Some(_) | None => {} // deprecated codes dropped
            },
            _ => current.push(c),
        }
    }
    if !current.is_empty() {
        argv.push(current);
    }
    argv
}

/// Parses one .desktop file's text into an [`AppEntry`]. Lenient by spec:
/// unknown keys and sections are ignored, malformed lines skipped.
#[bon::builder]
pub fn parse(id: &str, path: &std::path::Path, text: &str, locale: &str) -> AppEntry {
    let mut entry = AppEntry {
        id: id.to_string(),
        path: path.to_path_buf(),
        ..Default::default()
    };
    let mut section = String::new();
    // Kept apart so line order cannot let a plain `Name` overwrite a localized
    // one that matched: the spec's precedence is localized over plain.
    let mut plain_name: Option<String> = None;
    let mut localized_name: Option<String> = None;
    let mut localized_score = 0u8;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value.trim());
        match (section.as_str(), key) {
            ("Desktop Entry", "Name") => plain_name = Some(value.to_string()),
            ("Desktop Entry", key) if key.starts_with("Name[") => {
                if let Some(tag) = locale_tag(key) {
                    // The best matching tag wins: language, then territory,
                    // then modifier — never byte equality on the raw key
                    // (`fr-CA` must match `Name[fr_CA]`, `fr` must fall back).
                    let score = locale_score(tag, locale);
                    if score > 0 && score > localized_score {
                        localized_score = score;
                        localized_name = Some(value.to_string());
                    }
                }
            }
            ("Desktop Entry", "Icon") => entry.icon = value.to_string(),
            ("Desktop Entry", "Exec") => entry.exec = value.to_string(),
            ("Desktop Entry", "TryExec") => entry.try_exec = Some(value.to_string()),
            ("Desktop Entry", "NoDisplay") => entry.no_display = value == "true",
            ("Desktop Entry", "Hidden") => entry.hidden = value == "true",
            ("Desktop Entry", "Terminal") => entry.run_in_terminal = value == "true",
            ("Desktop Entry", "Categories") => {
                entry.categories = value
                    .split(';')
                    .filter(|c| !c.is_empty())
                    .map(String::from)
                    .collect();
            }
            ("Desktop Entry", "Actions") => {
                for id in value.split(';').filter(|a| !a.is_empty()) {
                    entry.actions.push(DesktopAction {
                        id: id.to_string(),
                        ..Default::default()
                    });
                }
            }
            ("", _) => {}
            _ => {
                if let Some(action) = entry
                    .actions
                    .iter_mut()
                    .find(|action| section == format!("Desktop Action {}", action.id))
                {
                    match key {
                        "Name" => action.name = value.to_string(),
                        "Exec" => action.exec = value.to_string(),
                        "Icon" => action.icon = Some(value.to_string()),
                        _ => {}
                    }
                }
            }
        }
    }
    entry.name = localized_name.or(plain_name).unwrap_or_default();
    entry
}

/// The locale tag out of a `Name[fr_CA.UTF-8]`-style key.
fn locale_tag(key: &str) -> Option<&str> {
    key.strip_prefix("Name[")
        .and_then(|rest| rest.strip_suffix(']'))
        .map(|tag| tag.split('.').next().unwrap_or(tag))
}

/// One tag's (language, territory, modifier), separators normalized
/// (`fr_CA.UTF-8`, `fr-CA@euro`, `fr` all parse).
fn locale_parts(tag: &str) -> (Option<&str>, Option<&str>, Option<&str>) {
    let base = tag.split('.').next().unwrap_or(tag);
    let (base, modifier) = match base.split_once('@') {
        Some((b, m)) => (b, Some(m)),
        None => (base, None),
    };
    let (language, territory) = match base.split_once(['_', '-']) {
        Some((l, t)) if !t.is_empty() => (l, Some(t)),
        _ => (base, None),
    };
    let language = if language.is_empty() {
        None
    } else {
        Some(language)
    };
    (language, territory, modifier)
}

/// How well a `Name[..]` key's tag matches the caller's locale:
/// 4 = language + territory + modifier, 3 = language + territory,
/// 2 = language + modifier, 1 = language only, 0 = no match. A key's
/// territory or modifier must match the locale's exactly; a key without them
/// matches any locale of the same language (the spec's fallback: `fr`
/// matches `fr_CA`).
fn locale_score(tag: &str, locale: &str) -> u8 {
    let (key_lang, key_territory, key_modifier) = locale_parts(tag);
    let (lang, locale_territory, locale_modifier) = locale_parts(locale);
    let Some(key_lang) = key_lang else { return 0 };
    let Some(lang) = lang else { return 0 };
    if !key_lang.eq_ignore_ascii_case(lang) {
        return 0;
    }
    if let Some(territory) = key_territory {
        match locale_territory {
            Some(mine) if mine.eq_ignore_ascii_case(territory) => {}
            _ => return 0,
        }
    }
    if let Some(modifier) = key_modifier {
        if Some(modifier) != locale_modifier {
            return 0;
        }
    }
    match (key_territory.is_some(), key_modifier.is_some()) {
        (true, true) => 4,
        (true, false) => 3,
        (false, true) => 2,
        (false, false) => 1,
    }
}

#[cfg(test)]
#[path = "entry_tests.rs"]
mod entry_tests;
