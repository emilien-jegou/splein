// Responsibility: Reads one `riode_grammar!` declaration — the grammar's name, the value its words
// build, and the word table itself — so the renderer can emit both doors from one source.

use proc_macro2::TokenStream as TokenStream2;
use syn::parse::{Parse, ParseStream};
use syn::{
    braced, Attribute, Expr, Ident, LitStr, Token, Type, Visibility,
};

/// One `riode_grammar!` declaration, as written.
pub(crate) struct Declaration {
    /// The doc comment the author wrote, copied onto both doors.
    pub docs: Vec<Attribute>,
    /// The visibility of the run-time twin; the dispatch macro is exported regardless.
    pub vis: Visibility,
    /// The grammar's name — the word a prop bundle names, and the stem of the twin.
    pub name: Ident,
    /// The value type, written as the author spells it in their own crate.
    pub ty: Type,
    /// `"coral" => Accent::Coral`, in the order the author wrote them.
    pub words: Vec<(LitStr, Expr)>,
    /// The table again, as tokens, so the dispatch macro can re-emit it verbatim.
    pub table: TokenStream2,
}

impl Parse for Declaration {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let docs = input.call(Attribute::parse_outer)?;
        let vis: Visibility = input.parse()?;
        let name: Ident = input.parse()?;
        input.parse::<Token![:]>()?;
        let ty: Type = input.parse()?;
        let content;
        braced!(content in input);
        let table: TokenStream2 = content.parse()?;
        let words = syn::parse2::<Words>(table.clone())?.into_words();
        Ok(Self {
            docs,
            vis,
            name,
            ty,
            words,
            table,
        })
    }
}

/// The word table on its own, so the declaration parser and the dispatch parser share one reader.
pub(crate) struct Words(Vec<(LitStr, Expr)>);

impl Words {
    /// The words in the order they were written.
    pub(crate) fn into_words(self) -> Vec<(LitStr, Expr)> {
        self.0
    }
}

impl Parse for Words {
    fn parse(input: ParseStream<'_>) -> syn::Result<Self> {
        let mut words = Vec::new();
        while !input.is_empty() {
            let word: LitStr = input.parse()?;
            input.parse::<Token![=>]>()?;
            words.push((word, input.parse()?));
            if input.peek(Token![,]) {
                input.parse::<Token![,]>()?;
            }
        }
        if words.is_empty() {
            return Err(input.error(
                "a grammar needs at least one word, as `\"word\" => Expression`",
            ));
        }
        Ok(Self(words))
    }
}
