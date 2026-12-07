// Responsibility: A message handle — a key, its arguments, and the render that resolves them late.

use std::fmt::{self, Display};

use fluent_bundle::{FluentArgs, FluentValue};

use crate::i18n::I18n;

/// One argument value.
///
/// Owned rather than borrowed, because a [`Text`] outlives the call site that
/// built it: `i18n.t("x").arg("app", &name.get())` must stay renderable after
/// `name` is dropped and replaced by the next frame's string.
#[derive(Clone, Debug, PartialEq)]
pub enum ArgValue {
    /// Text, inserted verbatim.
    Text(String),
    /// A whole number — also what drives plural selection.
    Int(i64),
    /// A fraction.
    Float(f64),
}

impl From<&str> for ArgValue {
    fn from(value: &str) -> Self {
        Self::Text(value.to_string())
    }
}

impl From<&String> for ArgValue {
    fn from(value: &String) -> Self {
        Self::Text(value.clone())
    }
}

impl From<String> for ArgValue {
    fn from(value: String) -> Self {
        Self::Text(value)
    }
}

impl From<i64> for ArgValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<u64> for ArgValue {
    fn from(value: u64) -> Self {
        // Clamped, not cast: a count larger than `i64` is not a plural selection
        // any catalog has a form for, and a wrap would pick the wrong form.
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<usize> for ArgValue {
    fn from(value: usize) -> Self {
        Self::Int(i64::try_from(value).unwrap_or(i64::MAX))
    }
}

impl From<i32> for ArgValue {
    fn from(value: i32) -> Self {
        Self::Int(value.into())
    }
}

impl From<f64> for ArgValue {
    fn from(value: f64) -> Self {
        Self::Float(value)
    }
}

/// A message waiting to be rendered.
///
/// Late binding is the whole point: the locale, the arguments and the catalog
/// are all read at [`Text::get`], so one handle is correct in every
/// configuration and a locale change re-renders without rebuilding the tree.
#[derive(Clone)]
pub struct Text {
    i18n: I18n,
    key: String,
    attribute: Option<String>,
    args: Args,
}

/// A message's arguments: an ordered map with one setter.
///
/// They used to be a `Vec` that `arg`/`count` *pushed* to, with `build_args`
/// re-`set`ting each pair into Fluent's map later. Two bindings of one name both
/// survived until that render, so the earlier value was gone from the output but
/// still visible in `Debug`, and nothing in the type said which would win. One
/// `set` means a duplicate is a replacement by construction.
#[derive(Clone, Debug, Default)]
struct Args(Vec<(String, ArgValue)>);

impl Args {
    /// Binds `key`, replacing a previous binding in place — a rebound argument
    /// keeps its slot, so the order the catalog sees does not depend on which
    /// binding was last.
    fn set(&mut self, key: String, value: ArgValue) {
        match self.0.iter_mut().find(|(held, _)| *held == key) {
            Some(entry) => entry.1 = value,
            None => self.0.push((key, value)),
        }
    }

    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    fn iter(&self) -> std::slice::Iter<'_, (String, ArgValue)> {
        self.0.iter()
    }
}

impl Text {
    pub(crate) fn new(i18n: I18n, key: impl Into<String>) -> Self {
        Self {
            i18n,
            key: key.into(),
            attribute: None,
            args: Args::default(),
        }
    }

    /// Selects the plural category. `count` is also exposed as `$count`, which
    /// is the name Fluent's selectors conventionally read.
    pub fn count(mut self, count: impl Into<ArgValue>) -> Self {
        // `impl Into<ArgValue>`, not `i64`: the count a caller actually has is
        // `items.len()`, and a `usize` that does not compile here pushes people
        // onto `.arg("count", len)`, which selects no plural category at all.
        self.args.set("count".to_string(), count.into());
        self
    }

    /// Binds a placeholder (`{ $app }`).
    pub fn arg(mut self, key: impl Into<String>, value: impl Into<ArgValue>) -> Self {
        self.args.set(key.into(), value.into());
        self
    }

    /// Reads a compound message's attribute (`.label`, `.tooltip`) instead of
    /// its value.
    pub fn attribute(mut self, name: impl Into<String>) -> Self {
        self.attribute = Some(name.into());
        self
    }

    /// Whether the catalog defines this key. A missing key renders as itself;
    /// this answers the question the dev overlay asks.
    pub fn is_missing(&self) -> bool {
        self.render().is_none()
    }

    /// The rendered string. A key no catalog defines renders as the key: never
    /// empty (indistinguishable from a layout bug) and never a panic (a missing
    /// translation must not take down a bar).
    pub fn get(&self) -> String {
        self.render().unwrap_or_else(|| self.key.clone())
    }

    /// The key, for a caller that reports misses.
    pub fn key(&self) -> &str {
        &self.key
    }

    fn render(&self) -> Option<String> {
        let locale = self.i18n.locale_value();
        let args = self.build_args();
        self.i18n
            .render(&locale, &self.key, self.attribute.as_deref(), args.as_ref())
    }

    fn build_args(&self) -> Option<FluentArgs<'_>> {
        if self.args.is_empty() {
            return None;
        }
        let mut args = FluentArgs::new();
        for (key, value) in self.args.iter() {
            let value = match value {
                ArgValue::Text(text) => FluentValue::from(text.as_str()),
                ArgValue::Int(number) => FluentValue::from(*number),
                ArgValue::Float(number) => FluentValue::from(*number),
            };
            args.set(key.as_str(), value);
        }
        Some(args)
    }
}

impl Display for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.get())
    }
}

impl fmt::Debug for Text {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Text")
            .field("key", &self.key)
            .field("attribute", &self.attribute)
            .field("args", &self.args)
            .finish()
    }
}
