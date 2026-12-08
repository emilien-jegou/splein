// Responsibility: Riode-specific attribute normalization (Tailwind, shorthands) and value wrapping.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use rstml::node::{KVAttributeValue, KeyedAttribute, KeyedAttributeValue};

/// The setter a plain attribute name reaches: `bind-ref` → `bind_ref`, `ref` → `bind_ref`.
pub(crate) fn plain_method(key: &str) -> String {
    if key == "ref" {
        return "bind_ref".to_string();
    }
    key.replace('-', "_")
}

/// The setter an attribute name reaches, or the sentence saying why it reaches nothing.
///
/// A name is either plain (`gap`, `bind-ref`) or namespaced (`on:pointer-down`). A namespaced name is
/// resolved against its namespace, which owns its members — so a typo is refused here, naming the
/// members, instead of flattening into a property lookup that reports a name the author never wrote.
/// This is the one resolution point: `<g on:click>` and a component's own namespace reach a typo the
/// same way.
pub(crate) fn attr_method(key: &str) -> Result<String, String> {
    match riode_grammar::namespace::split(key) {
        Some((namespace, member)) => riode_macro_support::schema::resolve(namespace, member),
        None => Ok(plain_method(key)),
    }
}

/// The reason a name is not a spelling, or `None` when it is one.
///
/// An attribute is written kebab: `max-lines`, `on:pointer-down`. The underscore is the *Rust*
/// spelling of the same word — `max_lines` is the setter, `pointer_down` the member — and accepting
/// both meant the taught spelling and the parsed spelling disagreed, which is how a page stays wrong
/// for a year while the compiler says nothing.
fn not_a_spelling(key: &str) -> Option<String> {
    if !key.contains('_') {
        return None;
    }
    let kebab = key.replace('_', "-");
    Some(match riode_grammar::namespace::split(key) {
        Some(_) => format!(
            "view!: `{key}` is not a member spelling: a namespace member is kebab — write `{kebab}`"
        ),
        None => format!(
            "view!: `{key}` is not an attribute spelling: an attribute is kebab — write `{kebab}`"
        ),
    })
}

/// [`attr_method`] for the attribute that carries the name, with the sentence placed on it.
///
/// The message is the schema's; the span is this layer's, because the schema never sees a view.
pub(crate) fn attr_method_at(attr: &KeyedAttribute) -> syn::Result<String> {
    let key = crate::engine::ast::node_name_string(&attr.key);
    if let Some(message) = not_a_spelling(&key) {
        return Err(syn::Error::new_spanned(&attr.key, message));
    }
    // An event is a member of `on`, and the namespace is what knows the members: a flat `on-click`
    // reaches a setter by name-mangling alone, so it could never tell an author which events exist.
    // One door, and it is the one that lists them.
    if let Some(member) = key.strip_prefix("on-") {
        return Err(syn::Error::new_spanned(
            &attr.key,
            format!("view!: `{key}` is not an attribute spelling: an event is a member of the `on` namespace — write `on:{member}`"),
        ));
    }
    attr_method(&key).map_err(|message| syn::Error::new_spanned(&attr.key, message))
}

pub(crate) fn attr_value_tokens(attr: &KeyedAttribute) -> TokenStream2 {
    match &attr.possible_value {
        KeyedAttributeValue::Binding(_) => {
            quote! { ::std::compile_error!("view!: closure bindings not supported") }
        }
        KeyedAttributeValue::Value(v) => match &v.value {
            KVAttributeValue::Expr(syn::Expr::Block(b))
                if b.attrs.is_empty() && b.label.is_none() =>
            {
                strip_braces(&b.block)
            }
            KVAttributeValue::Expr(e) => quote! { #e },
            KVAttributeValue::InvalidBraced(b) => crate::engine::nested_element_value(&b.body),
        },
        KeyedAttributeValue::None => quote! { true },
    }
}

pub(crate) fn strip_braces(block: &syn::Block) -> TokenStream2 {
    use quote::ToTokens;
    if block.stmts.len() == 1 {
        if let Some(syn::Stmt::Expr(e, None)) = block.stmts.first() {
            return e.to_token_stream();
        }
    }
    block.to_token_stream()
}

/// The value an attribute lowers to, and the one place a handler is not just a value.
///
/// **A handler expression is the handler**, with one exception Rust forces: a method path has no
/// value. `on:click={close}` is a function item, which is a `Fn`, so it is handed over as written.
/// `on:click={count.increment}` names a method on a signal — `increment(&self)` — and Rust has no
/// partial application to turn that into a value, so the macro supplies the call: `move |_| (count).
/// increment()`. The event is dropped, because the methods this serves take none; a handler that
/// wants it is written as a closure.
///
/// That is the whole rule, and it is *not* "a field access is special": the shape decides, and the
/// shapes are Rust's own. A field holding a handler (`on:click={state.on_close}`) is the same shape
/// as `count.increment`, so it is rewritten the same way — and then fails, because
/// `(state).on_close()` asks for a method that does not exist (`E0599`). Nothing is silently invoked
/// that the author meant to forward, which is the point, but the diagnostic names a missing method
/// rather than the real mistake. Forwarding a stored handler is `invoke`, inside a closure:
/// `on:click={move |e| state.on_close.invoke(e)}`. A `Handler<T>` is not callable — `(h)(e)` is
/// `E0618` — and it is not a closure either, so the bare value is `E0277`; `invoke` is the one
/// shape that works, and it carries the stored handler's own `Propagation`.
pub(crate) fn attr_value(key: &str, attr: &KeyedAttribute) -> TokenStream2 {
    if key.starts_with("on:") {
        if let Some(syn::Expr::Field(syn::ExprField { base, member, .. })) = attr_expr(attr) {
            return quote! { move |_| (#base).#member() };
        }
    }
    attr_value_tokens(attr)
}

/// Refuses a struct literal written bare in prop position: `x=Foo { a: 1 }`.
///
/// The value parser allows an eager brace (`syn`'s `AllowStruct(true)`), so the bare form parses —
/// and that same eagerness is why it cannot be allowed. A prop value is written bare by convention,
/// so the next brace a reader sees after a value is meant to be a *block attribute*; when the value
/// happens to be a path, `fill=tone {..paint}` is read as the struct literal `tone { ..paint }` and
/// the attribute that was meant to follow disappears into it. Neither spelling says which it meant,
/// so the rule removes the ambiguity instead of explaining it: a struct literal takes braces.
///
/// The braced form is `Expr::Block` holding one `Expr::Struct`, which `strip_braces` unwraps — so
/// `x={Foo { a: 1 }}` is the same value, and the brace after it can only be a block attribute.
///
/// Only the *top-level* unbraced shape is refused: a struct literal nested in a call or an array
/// (`items=[Foo { a: 1 }]`) is unaffected, because no following brace can extend it.
pub(crate) fn refuse_unbraced_struct_literal(key: &str, attr: &KeyedAttribute) -> syn::Result<()> {
    let KeyedAttributeValue::Value(v) = &attr.possible_value else {
        return Ok(());
    };
    let KVAttributeValue::Expr(syn::Expr::Struct(body)) = &v.value else {
        return Ok(());
    };
    Err(syn::Error::new_spanned(
        body,
        format!(
            "`{key}=… {{ … }}` is a struct literal, so it takes braces here: `{key}={{…}}`. A brace \
             written bare is read as a struct body, which is how `{key}=value {{ … }}` loses the \
             attribute that follows."
        ),
    ))
}

pub(crate) fn attr_expr(attr: &KeyedAttribute) -> Option<syn::Expr> {
    match &attr.possible_value {
        KeyedAttributeValue::Value(v) => match &v.value {
            KVAttributeValue::Expr(syn::Expr::Block(b))
                if b.attrs.is_empty() && b.label.is_none() =>
            {
                if b.block.stmts.len() == 1 {
                    if let Some(syn::Stmt::Expr(e, None)) = b.block.stmts.first() {
                        return Some(e.clone());
                    }
                }
                Some(syn::Expr::Block(b.clone()))
            }
            KVAttributeValue::Expr(e) => Some(e.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod unbraced_struct_literal_tests {
    use super::refuse_unbraced_struct_literal;
    use quote::quote;
    use rstml::node::{KeyedAttribute, Node, NodeAttribute};

    /// The value of the first attribute of `<g …>`, as the lowering sees it.
    fn value(source: proc_macro2::TokenStream) -> KeyedAttribute {
        let (nodes, errors) = rstml::Parser::new(rstml::ParserConfig::default())
            .parse_recoverable(source)
            .split_vec();
        assert!(errors.is_empty(), "{errors:#?}");
        let [Node::Element(element)] = nodes.as_slice() else {
            panic!("expected one element");
        };
        let [NodeAttribute::Attribute(attribute)] = element.attributes() else {
            panic!("expected one attribute");
        };
        attribute.clone()
    }

    /// The bare form parses — an eager brace is allowed — and the rule refuses it anyway, because
    /// the brace after a value is how a block attribute is written.
    #[test]
    fn a_bare_struct_literal_is_refused_and_the_message_names_the_braces() {
        let attribute = value(quote! { <g point=Point { x: 1.0 } /> });

        let error = refuse_unbraced_struct_literal("point", &attribute)
            .expect_err("a bare struct literal is refused");

        assert!(error.to_string().contains("`point={…}`"), "{error}");
        assert!(error.to_string().contains("takes braces"), "{error}");
    }

    /// The braced form is the fix, and it is the shape that compiles.
    #[test]
    fn the_braced_form_is_accepted() {
        let attribute = value(quote! { <g point={Point { x: 1.0 }} /> });

        refuse_unbraced_struct_literal("point", &attribute).expect("braced is the spelling");
    }

    /// A value whose brace is *after* it is the same shape, and the same refusal: `tone {..paint}`
    /// parses as a struct literal with a functional update, so the attribute that was meant to
    /// follow is inside it.
    #[test]
    fn a_value_that_swallowed_the_next_attribute_is_refused() {
        let attribute = value(quote! { <g fill=tone {..paint} /> });

        let error = refuse_unbraced_struct_literal("fill", &attribute)
            .expect_err("the spread body is read as a struct body");

        assert!(error.to_string().contains("`fill={…}`"), "{error}");
    }

    /// Nested is not top-level: nothing can extend `[Foo { a: 1 }]`, so it stays a value.
    #[test]
    fn a_nested_struct_literal_is_not_a_site() {
        let attribute = value(quote! { <g items=[Foo { a: 1 }] /> });

        refuse_unbraced_struct_literal("items", &attribute).expect("nested is unaffected");
    }
}

#[cfg(test)]
mod event_spelling_tests {
    use quote::quote;

    /// An event is a member of `on`, and the flat spelling is refused *by name*, pointing at the
    /// namespace that lists the members.
    ///
    /// One name, one door: `on-input` reached `on_input` by name-mangling alone, so it could never
    /// tell an author which events exist — the whole reason the namespace is the resolution point.
    /// A run's events are written on the run: `text:` is "the runs I own" and carries *values*, so
    /// no handler is a member of it.
    ///
    /// The refusal is the namespace answering, which is why it lists the members an author *can*
    /// write — and a container that wants a run's edit as its own event is a component with a prop.
    #[test]
    fn the_text_namespace_carries_no_handler() {
        let message = crate::engine::view_expand(quote! {
            <col text:on-input={move |_e: &riode_core::input::InputInfo| {}}>"x"</col>
        })
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
        assert!(
            message.contains("not a member of the `text` namespace"),
            "{message}"
        );
        assert!(!message.contains("`on_input`"), "no member is a handler: {message}");
    }

    #[test]
    fn a_flat_event_name_is_refused_with_its_namespaced_spelling() {
        let message = crate::engine::view_expand(quote! {
            <text on-input={move |_e: &riode_core::input::InputInfo| {}}>"x"</text>
        })
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
        assert!(message.contains("on:input"), "{message}");
        assert!(message.contains("`on` namespace"), "{message}");
    }
}
