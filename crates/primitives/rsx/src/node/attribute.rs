// Responsibility: Parses RSX attribute forms and emits their syntax tokens.

use proc_macro2::TokenStream;
use quote::ToTokens;
use syn::{
    ext::IdentExt,
    parse::{discouraged::Speculative, Parse, ParseStream},
    parse_quote,
    punctuated::Punctuated,
    spanned::Spanned,
    token::{Brace, Comma, Paren},
    Attribute, Expr, Ident, Lit, Pat, PatType, Token,
};

use super::{parse::parse_valid_block_expr, InvalidBlock};
use crate::{
    node::{NodeBlock, NodeName},
    parser::recoverable::{ParseRecoverable, RecoverableContext},
};

/// One condition's parsed parts: the leading negation, the key, its comparison, its expression and
/// the predicate chain.
type ParsedCondition = (
    Option<Token![!]>,
    NodeName,
    Vec<Ident>,
    Option<ConditionalComparison>,
    Option<Expr>,
    Vec<(ConditionalJoin, ConditionalPredicate)>,
);

#[derive(Clone, Debug, syn_derive::ToTokens)]
pub struct AttributeValueExpr {
    pub token_eq: Token![=],
    pub value: KVAttributeValue,
}

#[derive(Clone, Debug, syn_derive::ToTokens)]
pub enum KVAttributeValue {
    Expr(Expr),
    InvalidBraced(InvalidBlock),
}

impl AttributeValueExpr {
    ///
    /// Returns string representation of inner value,
    /// if value expression contain something that can be treated as displayable
    /// literal.
    ///
    /// Example of displayable literals:
    /// `"string"`      // string
    /// `'c'`           // char
    /// `0x12`, `1231`  // integer - converted to decimal form
    /// `0.12`          // float point value - converted to decimal form
    /// `true`, `false` // booleans
    ///
    /// Examples of literals that also will be non-displayable:
    /// `b'a'`     // byte
    /// `b"asdad"` // byte-string
    ///
    /// Examples of non-static non-displayable expressions:
    /// `{ x + 1}`     // block of code
    /// `y`            // usage of variable
    /// `|v| v + 1`    // closure is valid expression too
    /// `[1, 2, 3]`    // arrays,
    /// `for/while/if` // any controll flow
    /// .. and this list can be extended
    ///
    /// Adapted from leptos
    pub fn value_literal_string(&self) -> Option<String> {
        match &self.value {
            KVAttributeValue::Expr(Expr::Lit(l)) => match &l.lit {
                Lit::Str(s) => Some(s.value()),
                Lit::Char(c) => Some(c.value().to_string()),
                Lit::Int(i) => Some(i.base10_digits().to_string()),
                Lit::Float(f) => Some(f.base10_digits().to_string()),
                Lit::Bool(b) => Some(b.value.to_string()),
                _ => None,
            },
            _ => None,
        }
    }
}

#[derive(Clone, Debug, syn_derive::ToTokens)]
pub enum KeyedAttributeValue {
    Binding(FnBinding),
    Value(AttributeValueExpr),
    None,
}

impl KeyedAttributeValue {
    pub fn to_value(&self) -> Option<&AttributeValueExpr> {
        match self {
            KeyedAttributeValue::Value(v) => Some(v),
            KeyedAttributeValue::None => None,
            KeyedAttributeValue::Binding(_) => None,
        }
    }
}
///
/// Element attribute with fixed key.
///
/// Example:
/// key=value // attribute with ident as value
/// key // attribute without value
#[derive(Clone, Debug, syn_derive::ToTokens)]
pub struct KeyedAttribute {
    /// Key of the element attribute.
    pub key: NodeName,
    /// Value of the element attribute.
    pub possible_value: KeyedAttributeValue,
}
impl KeyedAttribute {
    ///
    /// Returns string representation of inner value,
    /// if value expression contain something that can be treated as displayable
    /// literal.
    ///
    /// Example of displayable literals:
    /// `"string"`      // string
    /// `'c'`           // char
    /// `0x12`, `1231`  // integer - converted to decimal form
    /// `0.12`          // float point value - converted to decimal form
    /// `true`, `false` // booleans
    ///
    /// Examples of literals that also will be non-displayable:
    /// `b'a'`     // byte
    /// `b"asdad"` // byte-string
    ///
    /// Examples of non-static non-displayable expressions:
    /// `{ x + 1}`     // block of code
    /// `y`            // usage of variable
    /// `|v| v + 1`    // closure is valid expression too
    /// `[1, 2, 3]`    // arrays,
    /// `for/while/if` // any controll flow
    /// .. and this list can be extended
    ///
    /// Adapted from leptos
    pub fn value_literal_string(&self) -> Option<String> {
        self.possible_value
            .to_value()
            .and_then(|v| v.value_literal_string())
    }

    pub fn value(&self) -> Option<&Expr> {
        self.possible_value.to_value().and_then(|v| match &v.value {
            KVAttributeValue::Expr(expr) => Some(expr),
            KVAttributeValue::InvalidBraced(_) => None,
        })
    }

    // Checks if error is about eof.
    // This error is known to report Span::call_site.
    // Correct them to point to ParseStream
    pub(crate) fn correct_expr_error_span(error: syn::Error, input: ParseStream) -> syn::Error {
        let error_str = error.to_string();
        if error_str.starts_with("unexpected end of input") {
            let stream = input
                .parse::<TokenStream>()
                .expect("BUG: Token stream should always be parsable");
            return syn::Error::new(
                stream.span(),
                format!("failed to parse expression: {}", error),
            );
        }
        error
    }
}

/// Represent arguments of closure.
/// One can use it to represent variable binding from one scope to another.
#[derive(Clone, Debug)]
pub struct FnBinding {
    pub paren: Paren,
    pub inputs: Punctuated<Pat, Comma>,
}

// Copy - pasted from syn1 closure argument parsing
fn closure_arg(input: ParseStream) -> syn::Result<Pat> {
    let attrs = input.call(Attribute::parse_outer)?;
    let mut pat: Pat = Pat::parse_single(input)?;

    if input.peek(Token![:]) {
        Ok(Pat::Type(PatType {
            attrs,
            pat: Box::new(pat),
            colon_token: input.parse()?,
            ty: input.parse()?,
        }))
    } else {
        match &mut pat {
            Pat::Ident(pat) => pat.attrs = attrs,
            Pat::Lit(pat) => pat.attrs = attrs,
            Pat::Macro(pat) => pat.attrs = attrs,
            Pat::Or(pat) => pat.attrs = attrs,
            Pat::Path(pat) => pat.attrs = attrs,
            Pat::Range(pat) => pat.attrs = attrs,
            Pat::Reference(pat) => pat.attrs = attrs,
            Pat::Rest(pat) => pat.attrs = attrs,
            Pat::Slice(pat) => pat.attrs = attrs,
            Pat::Struct(pat) => pat.attrs = attrs,
            Pat::Tuple(pat) => pat.attrs = attrs,
            Pat::TupleStruct(pat) => pat.attrs = attrs,
            Pat::Type(_) => unreachable!("BUG: Type handled in if"),
            Pat::Verbatim(_) => {}
            Pat::Wild(pat) => pat.attrs = attrs,
            _ => unreachable!(),
        }
        Ok(pat)
    }
}

/// Sum type for Dyn and Keyed attributes.
///
/// Attributes is stored in opening tags.
#[derive(Clone, Debug, syn_derive::ToTokens)]
pub enum NodeAttribute {
    ///
    /// Element attribute that is computed from rust code block.
    ///
    /// Example:
    /// `<div {"some-fixed-key"}>` // attribute without value
    /// that is computed from string
    Block(NodeBlock),
    ///
    /// Element attribute with key, and possible value.
    /// Value is a valid Rust expression.
    ///
    /// Example:
    /// - `<div attr>`
    /// - `<div attr = value>`
    ///
    /// Value can be also in parens after key, but then it is parsed as closure
    /// arguments. Example:
    /// - `<div attr(x)>`
    /// - `<div attr(x: Type)>`
    Attribute(KeyedAttribute),
    /// Inline conditional declarations in an opening tag.
    Conditional(ConditionalAttribute),
}

#[derive(Clone, Debug)]
pub struct ConditionalAttribute {
    pub keyword_if: Ident,
    /// `if !@hovered` — the predicate is negated.
    pub negated: Option<Token![!]>,
    pub exposed_key: NodeName,
    /// `if @item.kind == Wide` — the field path read off the axis value.
    pub access: Vec<Ident>,
    pub comparison: Option<ConditionalComparison>,
    pub expected: Option<Expr>,
    pub additional: Vec<(ConditionalJoin, ConditionalPredicate)>,
    pub attributes: Vec<NodeAttribute>,
}

#[derive(Clone, Debug)]
pub enum ConditionalJoin {
    And(Token![&&]),
    Or(Token![||]),
}

#[derive(Clone, Debug)]
pub enum ConditionalComparison {
    Eq(Token![==]),
    Ne(Token![!=]),
    Lt(Token![<]),
    Le(Token![<=]),
    Gt(Token![>]),
    Ge(Token![>=]),
}

#[derive(Clone, Debug)]
pub struct ConditionalPredicate {
    /// `if @a && !@b` — this one predicate is negated.
    pub negated: Option<Token![!]>,
    pub exposed_key: NodeName,
    /// `if @item.kind == Wide` — the field path read off the axis value.
    pub access: Vec<Ident>,
    pub comparison: Option<ConditionalComparison>,
    pub expected: Option<Expr>,
}

impl ConditionalAttribute {
    fn parse_recoverable(parser: &mut RecoverableContext, input: ParseStream) -> syn::Result<Self> {
        let keyword_if = input.call(Ident::parse_any)?;
        let (negated, exposed_key, access, comparison, expected, additional) = if input.peek(Paren)
        {
            let content;
            syn::parenthesized!(content in input);
            let parsed = Self::parse_condition(&content)?;
            if !content.is_empty() {
                return Err(content.error("unexpected tokens after conditional expression"));
            }
            parsed
        } else {
            Self::parse_condition(input)?
        };
        let content;
        syn::braced!(content in input);
        let (attributes, _) = parser.parse_tokens_until_call(&content, |input| {
            if input.is_empty() {
                Ok(())
            } else {
                Err(input.error("expected end of conditional attribute body"))
            }
        });
        Ok(Self {
            keyword_if,
            negated,
            exposed_key,
            access,
            comparison,
            expected,
            additional,
            attributes,
        })
    }

    fn parse_condition(input: ParseStream) -> syn::Result<ParsedCondition> {
        let negated = Self::parse_negation(input)?;
        let exposed_key = NodeName::parse(input)?;
        if !matches!(exposed_key, NodeName::Exposed(_, _)) {
            return Err(syn::Error::new(
                exposed_key.span(),
                "conditional attributes must test an exposed `@name`",
            ));
        }
        let access = Self::parse_access(input)?;
        let (comparison, expected) = Self::parse_expected(input)?;
        let mut additional = Vec::new();
        loop {
            let join = if input.peek(Token![&&]) {
                Some(ConditionalJoin::And(input.parse()?))
            } else if input.peek(Token![||]) {
                Some(ConditionalJoin::Or(input.parse()?))
            } else {
                None
            };
            let Some(join) = join else { break };
            let negated = Self::parse_negation(input)?;
            let exposed_key = NodeName::parse(input)?;
            if !matches!(exposed_key, NodeName::Exposed(_, _)) {
                return Err(syn::Error::new(
                    exposed_key.span(),
                    "conditional attributes must test an exposed `@name`",
                ));
            }
            let access = Self::parse_access(input)?;
            let (comparison, expected) = Self::parse_expected(input)?;
            additional.push((
                join,
                ConditionalPredicate {
                    negated,
                    exposed_key,
                    access,
                    comparison,
                    expected,
                },
            ));
        }
        Ok((
            negated,
            exposed_key,
            access,
            comparison,
            expected,
            additional,
        ))
    }

    /// `!` before a predicate. `!` and `!=` are told apart by lookahead: `!=` belongs to the
    /// comparison of the *previous* predicate and is consumed there.
    fn parse_negation(input: ParseStream) -> syn::Result<Option<Token![!]>> {
        if input.peek(Token![!]) && !input.peek(Token![!=]) {
            Ok(Some(input.parse()?))
        } else {
            Ok(None)
        }
    }

    /// `@item.kind.depth` — the field path read off the axis's value.
    ///
    /// An axis may be a struct, so a predicate has to be able to name a field of it; the read stays
    /// one axis (`@item`), and everything after it is ordinary field access.
    fn parse_access(input: ParseStream) -> syn::Result<Vec<Ident>> {
        let mut access = Vec::new();
        while input.peek(Token![.]) {
            input.parse::<Token![.]>()?;
            access.push(input.call(Ident::parse_any)?);
        }
        Ok(access)
    }

    fn parse_expected(
        input: ParseStream,
    ) -> syn::Result<(Option<ConditionalComparison>, Option<Expr>)> {
        let comparison = if input.peek(Token![==]) {
            Some(ConditionalComparison::Eq(input.parse()?))
        } else if input.peek(Token![!=]) {
            Some(ConditionalComparison::Ne(input.parse()?))
        } else if input.peek(Token![<=]) {
            Some(ConditionalComparison::Le(input.parse()?))
        } else if input.peek(Token![>=]) {
            Some(ConditionalComparison::Ge(input.parse()?))
        } else if input.peek(Token![<]) {
            Some(ConditionalComparison::Lt(input.parse()?))
        } else if input.peek(Token![>]) {
            Some(ConditionalComparison::Gt(input.parse()?))
        } else {
            None
        };
        if let Some(comparison) = comparison {
            let fork = input.fork();
            let mut expected_tokens = TokenStream::new();
            while !fork.is_empty()
                && !fork.peek(Brace)
                && !fork.peek(Token![&&])
                && !fork.peek(Token![||])
            {
                expected_tokens.extend([fork.parse::<proc_macro2::TokenTree>()?]);
            }
            let expected = syn::parse2::<Expr>(expected_tokens)?;
            input.advance_to(&fork);
            Ok((Some(comparison), Some(expected)))
        } else {
            Ok((None, None))
        }
    }
}

impl quote::ToTokens for ConditionalAttribute {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.keyword_if.to_tokens(tokens);
        emit_condition(ConditionParts::from(self), tokens);
        emit_additional_conditions(&self.additional, tokens);
        emit_conditional_body(&self.attributes, tokens);
    }
}

struct ConditionParts<'a> {
    negated: Option<&'a Token![!]>,
    exposed_key: &'a NodeName,
    access: &'a [Ident],
    comparison: Option<&'a ConditionalComparison>,
    expected: Option<&'a Expr>,
}

impl<'a> From<&'a ConditionalAttribute> for ConditionParts<'a> {
    fn from(condition: &'a ConditionalAttribute) -> Self {
        Self {
            negated: condition.negated.as_ref(),
            exposed_key: &condition.exposed_key,
            access: &condition.access,
            comparison: condition.comparison.as_ref(),
            expected: condition.expected.as_ref(),
        }
    }
}

impl<'a> From<&'a ConditionalPredicate> for ConditionParts<'a> {
    fn from(condition: &'a ConditionalPredicate) -> Self {
        Self {
            negated: condition.negated.as_ref(),
            exposed_key: &condition.exposed_key,
            access: &condition.access,
            comparison: condition.comparison.as_ref(),
            expected: condition.expected.as_ref(),
        }
    }
}

fn emit_condition(condition: ConditionParts<'_>, tokens: &mut TokenStream) {
    if let Some(negated) = condition.negated {
        negated.to_tokens(tokens);
    }
    condition.exposed_key.to_tokens(tokens);
    for field in condition.access {
        Token![.](proc_macro2::Span::call_site()).to_tokens(tokens);
        field.to_tokens(tokens);
    }
    if let Some(comparison) = condition.comparison {
        comparison.to_tokens(tokens);
    }
    if let Some(expected) = condition.expected {
        expected.to_tokens(tokens);
    }
}

fn emit_additional_conditions(
    conditions: &[(ConditionalJoin, ConditionalPredicate)],
    tokens: &mut TokenStream,
) {
    for (join, condition) in conditions {
        match join {
            ConditionalJoin::And(token) => token.to_tokens(tokens),
            ConditionalJoin::Or(token) => token.to_tokens(tokens),
        }
        emit_condition(ConditionParts::from(condition), tokens);
    }
}

fn emit_conditional_body(attributes: &[NodeAttribute], tokens: &mut TokenStream) {
    let mut content = TokenStream::new();
    for attribute in attributes {
        attribute.to_tokens(&mut content);
    }
    syn::token::Brace::default().surround(tokens, |tokens| tokens.extend(content));
}

impl quote::ToTokens for ConditionalComparison {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        match self {
            Self::Eq(token) => token.to_tokens(tokens),
            Self::Ne(token) => token.to_tokens(tokens),
            Self::Lt(token) => token.to_tokens(tokens),
            Self::Le(token) => token.to_tokens(tokens),
            Self::Gt(token) => token.to_tokens(tokens),
            Self::Ge(token) => token.to_tokens(tokens),
        }
    }
}

impl ParseRecoverable for KeyedAttribute {
    fn parse_recoverable(parser: &mut RecoverableContext, input: ParseStream) -> Option<Self> {
        let key = NodeName::parse(input)
            .map_err(|e| parser.push_diagnostic(e))
            .ok()?;

        let possible_value = if input.peek(Paren) {
            KeyedAttributeValue::Binding(
                FnBinding::parse(input)
                    .map_err(|e| parser.push_diagnostic(e))
                    .ok()?,
            )
        } else if input.peek(Token![=]) {
            let eq = input
                .parse::<Token![=]>()
                .map_err(|e| parser.push_diagnostic(e))
                .ok()?;
            if input.is_empty() {
                parser.push_diagnostic(syn::Error::new(eq.span(), "missing attribute value"));
                return None;
            }

            let fork = input.fork();

            let rs = match parse_valid_block_expr(parser, &fork) {
                Ok(vbl) => {
                    input.advance_to(&fork);
                    KVAttributeValue::Expr(parse_quote!(#vbl))
                }

                Err(err) if input.fork().peek(Brace) && parser.config().recover_block => {
                    parser.push_diagnostic(err);
                    let ivb = parser.parse_simple(input)?;
                    KVAttributeValue::InvalidBraced(ivb)
                }
                Err(_) => {
                    let res = fork
                        .parse::<Expr>()
                        .map_err(|e| {
                            // if we stuck on end of input, span that is created will be call_site,
                            // so we need to correct it, in order to
                            // make it more IDE friendly.
                            if fork.is_empty() {
                                KeyedAttribute::correct_expr_error_span(e, input)
                            } else {
                                e
                            }
                        })
                        .map_err(|e| parser.push_diagnostic(e))
                        .ok()?;

                    input.advance_to(&fork);
                    KVAttributeValue::Expr(res)
                }
            };

            KeyedAttributeValue::Value(AttributeValueExpr {
                token_eq: eq,
                value: rs,
            })
        } else {
            KeyedAttributeValue::None
        };

        Some(KeyedAttribute {
            key,
            possible_value,
        })
    }
}

impl ParseRecoverable for NodeAttribute {
    fn parse_recoverable(parser: &mut RecoverableContext, input: ParseStream) -> Option<Self> {
        if input.peek(Ident::peek_any)
            && input
                .fork()
                .call(Ident::parse_any)
                .is_ok_and(|id| id == "if")
        {
            return ConditionalAttribute::parse_recoverable(parser, input)
                .map(NodeAttribute::Conditional)
                .map_err(|error| parser.push_diagnostic(error))
                .ok();
        }
        let node = if input.peek(Brace) {
            NodeAttribute::Block(parser.parse_recoverable(input)?)
        } else {
            NodeAttribute::Attribute(parser.parse_recoverable(input)?)
        };
        Some(node)
    }
}

impl Parse for FnBinding {
    fn parse(stream: ParseStream) -> syn::Result<Self> {
        let content;
        let paren = syn::parenthesized!(content in stream);
        let inputs = Punctuated::parse_terminated_with(&content, closure_arg)?;
        Ok(Self { paren, inputs })
    }
}

impl ToTokens for FnBinding {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.paren.surround(tokens, |tokens| {
            self.inputs.to_tokens(tokens);
        })
    }
}

#[cfg(test)]
mod exposed_attribute_tests {
    use super::ConditionalAttribute;
    use crate::{
        node::{Node, NodeAttribute, NodeName},
        Parser, ParserConfig,
    };
    use quote::quote;

    #[test]
    fn parses_exposed_attributes() {
        let parsed =
            Parser::new(ParserConfig::default()).parse_recoverable(quote! { <g @hover={hover} /> });
        let (nodes, errors) = parsed.split_vec();
        assert!(errors.is_empty(), "{errors:#?}");
        let [Node::Element(group)] = nodes.as_slice() else {
            panic!("expected one group element");
        };
        let [NodeAttribute::Attribute(attribute)] = group.attributes() else {
            panic!("expected one keyed attribute");
        };
        assert_eq!(attribute.key.to_string(), "@hover");
        assert!(matches!(attribute.key, NodeName::Exposed(_, _)));
        assert!(attribute.value().is_some());
    }

    #[test]
    fn parses_a_group_splat() {
        // `@=axes` publishes a whole group; the name after the `=` is a binding, so it is not the
        // `@name` spelling and the two cannot be confused for one another.
        let parsed =
            Parser::new(ParserConfig::default()).parse_recoverable(quote! { <g @=axes w=10 /> });
        let (nodes, errors) = parsed.split_vec();
        assert!(errors.is_empty(), "{errors:#?}");
        let [Node::Element(group)] = nodes.as_slice() else {
            panic!("expected one group element");
        };
        let [NodeAttribute::Attribute(attribute), NodeAttribute::Attribute(width)] =
            group.attributes()
        else {
            panic!("expected the splat and one prop");
        };
        assert_eq!(attribute.key.to_string(), "@=axes");
        assert!(matches!(attribute.key, NodeName::Splat(_, _, _)));
        assert!(attribute.value().is_none());
        assert_eq!(width.key.to_string(), "w");
    }

    #[test]
    fn parses_inline_conditional_attributes() {
        let parsed = Parser::new(ParserConfig::default())
            .parse_recoverable(quote! { <g @hover={hover} if @hover == true { fill=0x112233 } /> });
        let (nodes, errors) = parsed.split_vec();
        assert!(errors.is_empty(), "{errors:#?}");
        let [Node::Element(group)] = nodes.as_slice() else {
            panic!("expected one group element");
        };
        assert!(matches!(
            group.attributes(),
            [
                NodeAttribute::Attribute(_),
                NodeAttribute::Conditional(ConditionalAttribute {
                    attributes,
                    ..
                })
            ] if matches!(attributes.as_slice(), [NodeAttribute::Attribute(_)])
        ));
    }

    #[test]
    fn parses_boolean_conditional_shorthand() {
        let parsed = Parser::new(ParserConfig::default())
            .parse_recoverable(quote! { <g @hover={hover} if @hover { fill=0x112233 } /> });
        let (nodes, errors) = parsed.split_vec();
        assert!(errors.is_empty(), "{errors:#?}");
        let [Node::Element(group)] = nodes.as_slice() else {
            panic!("expected one group element");
        };
        let [NodeAttribute::Attribute(_), NodeAttribute::Conditional(conditional)] =
            group.attributes()
        else {
            panic!("expected exposed binding and conditional declaration");
        };
        assert!(conditional.comparison.is_none());
        assert!(conditional.expected.is_none());
    }

    #[test]
    fn parses_comparison_operators() {
        for (source, operator) in [
            (
                quote! { <g @value={value} if @value == 1 { fill=1 } /> },
                "==",
            ),
            (
                quote! { <g @value={value} if @value != 1 { fill=1 } /> },
                "!=",
            ),
            (
                quote! { <g @value={value} if @value < 1 { fill=1 } /> },
                "<",
            ),
            (
                quote! { <g @value={value} if @value <= 1 { fill=1 } /> },
                "<=",
            ),
            (
                quote! { <g @value={value} if @value > 1 { fill=1 } /> },
                ">",
            ),
            (
                quote! { <g @value={value} if @value >= 1 { fill=1 } /> },
                ">=",
            ),
        ] {
            let parsed = Parser::new(ParserConfig::default()).parse_recoverable(source);
            let (nodes, errors) = parsed.split_vec();
            assert!(errors.is_empty(), "operator {operator}: {errors:#?}");
            let [Node::Element(group)] = nodes.as_slice() else {
                panic!("expected one group element");
            };
            let [NodeAttribute::Attribute(_), NodeAttribute::Conditional(conditional)] =
                group.attributes()
            else {
                panic!("expected exposed binding and conditional declaration");
            };
            assert!(conditional.comparison.is_some());
            assert!(conditional.expected.is_some());
        }
    }
}
