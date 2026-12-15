// Responsibility: The practice rule table — each preferred spelling, the
// matcher that finds its sites, and the sentence naming why it is preferred.

/// What a rule looks at.
pub(crate) enum Matcher {
    /// A grammar parsed from a string literal in Rust: `Type::from("…")`. The
    /// needles are stored *without* the opening parenthesis, so this table's own
    /// source lines do not read as sites.
    Literal(&'static [&'static str]),
    /// A call passing two or more opaque arguments — `true`, `false`, `None`,
    /// `vec![]`, `Vec::new()`, `Default::default()`, `""`, `&[]`.
    OpaqueArguments,
    /// A `use_` hook taking more than three positional arguments.
    HookArity,
    /// A call whose callee's last path segment is one of these, by name — the
    /// manual wiring for a concept the engine now provides builtin.
    Call(&'static [&'static str]),
    /// A `<g>`/`<col>`/`<row>` whose first child is a bare `<text>` element.
    TextChild,
    /// An attribute written `={…}` whose braces hold one literal or one path.
    RedundantBraces,
    /// An `on:` attribute whose event name is written with underscores.
    PropSeparator,
    /// A type parameter bounded by `Display`/`ToString`, which is a rendering
    /// where an identity may be meant.
    DisplayIdentity,
    /// A function body whose code lines reach [`crate::bodies::BODY_BUDGET`] —
    /// the size signal, measured per body rather than per file.
    LongBody,
    /// A reactive handle called after an accessor or field — `handle.offset()()`,
    /// `(self.offset)()` — where `.get()` is clearer.
    DoubleSignalCall,
}

/// One preferred spelling: what the code says today, what it should say, and
/// the reason it should. A rule that cannot name the replacement is a rule that
/// gets muted, so `preferred` is not optional.
pub(crate) struct Practice {
    /// The rule id's suffix — part of the config contract, so renaming one is a
    /// breaking change to every consuming project's policy file.
    pub id: &'static str,
    pub matcher: Matcher,
    /// The spelling that replaces what the rule found.
    pub preferred: &'static str,
    /// One sentence, printed beside the finding.
    pub why: &'static str,
}

/// A public definition is wide past this many positional parameters.
pub(crate) const MAX_POSITIONAL: usize = 3;

/// The table. Every rule the family has, and the only place a new one is added.
///
/// Two families live here on purpose, because they are the same problem seen
/// from two sides. A **shorthand** is a grammar written as a string where the
/// compiler could have read it: at a call site (`Type::from("…")`) or as an
/// attribute (`shadow="…"`). An **unnamed argument** is a value the reader
/// cannot name: the fourth positional parameter, the `None` that means "no
/// anchor", the bare `true` that means "coast on release".
///
/// The shorthand macros do not all exist yet, and that is deliberate: the rule
/// lands first so the migration is a lint fix rather than a review comment, and
/// the message names the design it is being written against. A rule pointing at
/// a macro nobody has written is still pointing at the right answer — the
/// *runtime* spelling is the degrading one (`Transition::from_str` panics in
/// debug and substitutes in release).
///
/// **A rule needs a true premise, and the whole `attribute-*` family lost it.**
/// Those rules existed because an attribute literal reached a setter and a
/// run-time parser. That is now true of no prop: `fill`, `shadow`, `stroke`,
/// `outline`, `transition`, `enter` and `exit` are all `LITERAL`, so a
/// misspelling in any of them fails the build (checked by compiling
/// `shadow="nonsense"` and `exit="opacity oops"`). Warning on an attribute
/// spelling was asking for the *longer* form of an equally-checked value, which
/// is a style opinion rather than a rule — so the family is gone, matcher
/// included. A new rule belongs here only if it names something the compiler
/// cannot see.
pub(crate) const PRACTICES: &[Practice] = &[
    Practice {
        id: "shorthand-transition",
        matcher: Matcher::Literal(&["Transition::from", "Transition::from_str"]),
        preferred: "transition!(\"…\")",
        why: "a literal parsed while compiling cannot reach a running process as a typo",
    },
    Practice {
        id: "shorthand-shadow",
        matcher: Matcher::Literal(&["Shadow::from_str", "Shadow::parse"]),
        preferred: "shadow!(\"…\")",
        why: "the shadow grammar is fixed at expansion, so a bad literal is a build error",
    },
    Practice {
        id: "shorthand-stroke",
        matcher: Matcher::Literal(&["Stroke::from_str", "Stroke::parse"]),
        preferred: "stroke!(\"…\")",
        why: "the stroke grammar is fixed at expansion, so a bad literal is a build error",
    },
    Practice {
        id: "shorthand-fill",
        matcher: Matcher::Literal(&["Fill::from_str", "Fill::parse"]),
        preferred: "fill!(\"…\")",
        why: "a gradient or flat fill written as a literal is knowable at expansion",
    },
    Practice {
        id: "shorthand-drag",
        matcher: Matcher::Literal(&["DragSpec::from_str", "DragSpec::parse"]),
        preferred: "drag!(\"x snap=0,110,220 elastic=0.15\")",
        why: "the drag grammar is the one place five positional arguments became one sentence",
    },
    Practice {
        id: "shorthand-sizing",
        matcher: Matcher::Literal(&["Size::from_str", "Size::from"]),
        preferred: "sizing!(\"50%\")",
        why: "a size literal parsed at run time is the same value the prop already accepts",
    },
    Practice {
        id: "text-child-shorthand",
        matcher: Matcher::TextChild,
        preferred: "put the raw string on its parent (`<col>\"123\"</col>`); use the parent's `text:` props for that run",
        why: "parent `text:` props style only its own raw/computed text runs; nested `<text>` keeps its own props and events",
    },
    Practice {
        id: "redundant-braces",
        matcher: Matcher::RedundantBraces,
        preferred: "the bare value (`gap=8`, `fill=Solid::new(..)`, not `gap={8}`)",
        why: "the two spellings are the same tokens, so the braces only make a value look like a block",
    },
    Practice {
        id: "double-signal-call",
        matcher: Matcher::DoubleSignalCall,
        preferred: "read the returned handle explicitly — `handle.offset().get()`, `y.offset.get()`",
        why: "a second call is easy to mistake for another accessor; `.get()` makes the reactive read clear",
    },
    Practice {
        id: "prop-separator",
        matcher: Matcher::PropSeparator,
        preferred: "`on:pointer-down`, `max-lines` — an attribute name is kebab-case",
        why: "an attribute name is not a Rust name; the setter it reaches keeps the underscore",
    },
    Practice {
        id: "hook-subject",
        matcher: Matcher::Call(&[
            "use_transition",
            "use_animated",
            "use_spring",
            "use_velocity",
            "use_viewport_progress",
            "use_in_view",
            "use_flip",
            "use_follow",
        ]),
        preferred: "the method on the value — `t.bind(target)`, `card.viewport_progress()`, `r.flip(t, spring)`",
        why: "a hook whose first argument is the thing it is about reads better as a method on that thing",
    },
    Practice {
        id: "manual-layout-motion",
        matcher: Matcher::Call(&["use_layout"]),
        preferred: "the builtin layout motion — delete the hook; `layout-motion=\"none\"` opts a box out",
        why: "the engine measures the box's move and springs it home; `use_layout` samples a frame late and needs a trigger the engine does not",
    },
    Practice {
        id: "display-as-identity",
        matcher: Matcher::DisplayIdentity,
        preferred: "`Hash + Eq` for identity, `Display` for messages",
        why: "two values can print alike and still be different keys, and a cache that shares a key shares its state",
    },
    Practice {
        id: "shorthand-arity",
        matcher: Matcher::HookArity,
        preferred: "the chain form (`.map(…)`, `.once()`) or one spec value",
        why: "a fourth positional argument is unnameable at the call site",
    },
    Practice {
        id: "long-body",
        matcher: Matcher::LongBody,
        preferred: "one body, one job — split at the seam the name already implies",
        why: "a body past a screen cannot be reviewed, and its size is the only signal it has outgrown its name",
    },
    Practice {
        id: "flag-argument",
        matcher: Matcher::OpaqueArguments,
        preferred: "a marker method or a value type (`Position::Absolute`, `.absolute()`)",
        why: "two opaque arguments in one call mean the reader cannot name either",
    },
];
