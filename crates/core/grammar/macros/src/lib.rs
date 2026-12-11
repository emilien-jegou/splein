// Responsibility: The grammar authoring kit — `riode_grammar!` turns one word table into the
// build-time dispatch a prop bundle names and the run-time twin a `&str` reader calls.

//! A grammar a prop outside this repository can own, written once.
//!
//! The framework's own grammars live in `riode-grammar` as modules, and a third party could copy
//! that shape — but the half they cannot copy is the proc macro: a `view!` attribute lowers a
//! literal while the caller compiles, and only a proc macro can read that literal. Without this
//! crate, a third-party prop with a string form means forking the value-parser, which is exactly
//! the drift the one-parser rule exists to remove.
//!
//! So the kit is one function-like macro, and it is declarative: a table of words and the
//! expressions they build. It emits the three items a prop needs.
//!
//! ```
//! use riode_grammar_macros::riode_grammar;
//!
//! #[derive(Clone, Copy, Debug, PartialEq)]
//! pub enum Accent {
//!     Coral,
//!     Teal,
//! }
//!
//! riode_grammar! {
//!     /// The accent words a card accepts.
//!     pub accent: Accent {
//!         "coral" => Accent::Coral,
//!         "teal" => Accent::Teal,
//!     }
//! }
//!
//! fn main() {
//!     // The build-time door: the literal is resolved while the caller compiles, so a misspelling
//!     // is an error at the literal rather than a startup panic.
//!     assert_eq!(accent!("coral"), Accent::Coral);
//!     assert_eq!(accent!("CORAL"), Accent::Coral); // one word, however it is spelled
//!
//!     // The run-time door: the same table, for a value that only exists at run time.
//!     assert_eq!(parse_accent("teal"), Ok(Accent::Teal));
//!     assert!(parse_accent("tangerine").is_err());
//! }
//! ```
//!
//! A word is compared the way every grammar in this tree compares one — `riode_grammar::text::
//! normalize`: lowercase, `_` read as `-`, surrounding space dropped. That is the only leniency:
//! a vocabulary that wants `text_input` *and* `textInput` spells both in its table.
//!
//! What the kit deliberately does not do is a grammar with a shape — several words, an order, an
//! optional tail (`"0 2 4 #00000033"`). Those need a parser, and a parser a proc macro can call
//! must live in a library the proc macro depends on: that is `riode-grammar`'s modules plus a
//! renderer, and it is `roadmap/dsl.md`'s `riode-macro-grammar` item. A keyword table is the case
//! that needs no parser at all, which is why it is the one the kit can carry alone.
//!
//! ```compile_fail
//! use riode_grammar_macros::riode_grammar;
//!
//! #[derive(Clone, Copy)]
//! pub enum Accent {
//!     Coral,
//! }
//!
//! riode_grammar! {
//!     /// One word.
//!     pub accent: Accent {
//!         "coral" => Accent::Coral,
//!     }
//! }
//!
//! fn main() {
//!     // `tangerine` is not in the table, so this does not compile — the error names the literal
//!     // and lists the words it had.
//!     let _ = accent!("tangerine");
//! }
//! ```
//!
//! The generated items are the same three the framework's own tables have: an exported
//! `macro_rules!` named after the grammar, a `#[doc(hidden)]` bridge so `$crate` resolves in a
//! downstream crate, and `parse_<name>` for the `&str` door.
//!
//! Those framework tables are written with `riode-primitives`' internal `enum_prop!`, and they stay
//! there: each is generated alongside a `__prop` module and a row in the property schema, which is
//! a `#[prop]`-derive concern and meaningless outside the element crate. This kit exists for the
//! other side of that line — a prop whose grammar belongs to the crate that defines it. Wiring one
//! through the other would give the framework two declaration paths for one fact.

mod declaration;
mod render;

use proc_macro::TokenStream;

/// Declares a keyword grammar: a table of words and the expressions they build.
///
/// Emits `<name>!`, which resolves a literal at build time, and `parse_<name>`, which resolves a
/// `&str` at run time against the same table. See the crate docs for the shape and for what a
/// table cannot express.
#[proc_macro]
pub fn riode_grammar(input: TokenStream) -> TokenStream {
    let declaration = syn::parse_macro_input!(input as declaration::Declaration);
    render::declaration(&declaration).into()
}

/// The hidden half of a declared grammar: one literal resolved against the table it was declared
/// with. A call site never writes this — it is what `<name>!` expands to, reached through the
/// declaring crate's re-export so `$crate` keeps pointing at the right crate.
#[proc_macro]
pub fn __riode_grammar_value(input: TokenStream) -> TokenStream {
    let value = syn::parse_macro_input!(input as render::Value);
    match render::value(value) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}
