// Responsibility: Concrete RSTML AST node types, token inspection, and element expression lowering.

use super::children::children_vec;
use super::component_arms::{component_axis_arms, component_when_entries};
use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use riode_rsx::node::{
    ConditionalAttribute, ConditionalComparison, ConditionalJoin, Infallible, Node, NodeAttribute,
    NodeElement, NodeName,
};
use std::collections::HashMap;
use syn::spanned::Spanned;

pub(crate) type Element = NodeElement<Infallible>;
pub(crate) type ViewNode = Node<Infallible>;

pub(crate) struct EngineContext<'a> {
    pub el: &'a Element,
    pub flow: &'a FlowTables,
}

pub(crate) fn node_name_string(name: &NodeName) -> String {
    match name {
        NodeName::Path(p) => p
            .path
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect::<Vec<_>>()
            .join("::"),
        other => other.to_string().trim().to_string(),
    }
}

pub(crate) fn condition_expression(
    conditional: &ConditionalAttribute,
    exposed: &HashMap<String, TokenStream2>,
) -> syn::Result<TokenStream2> {
    fn predicate(
        negated: Option<&syn::Token![!]>,
        key: &NodeName,
        access: &[syn::Ident],
        comparison: Option<&ConditionalComparison>,
        expected: Option<&syn::Expr>,
        exposed: &HashMap<String, TokenStream2>,
    ) -> syn::Result<TokenStream2> {
        let name = node_name_string(key);
        let name = super::generic::exposed_name(&name).ok_or_else(|| {
            syn::Error::new_spanned(key, "view!: conditions must test an exposed `@name`")
        })?;
        // The binding is the tag's *typed* read of that declaration — an `Axis<T>` — so a bare
        // `if @name` asks the flag and a comparison asks the value, and the type of the comparison
        // comes from the declaration rather than from the literal on the right.
        let binding = exposed.get(&name).ok_or_else(|| {
            syn::Error::new_spanned(
                key,
                format!("view!: condition uses `@{name}` without an exposed binding"),
            )
        })?;
        // A field path reads the value (`@item.kind`), so it needs `get` even with no comparison;
        // a bare `@flag` is the flag itself.
        let read = if access.is_empty() && comparison.is_none() {
            quote! { (#binding).is_set() }
        } else {
            let fields = access.iter();
            quote! { (#binding).get() #(.#fields)* }
        };
        let test = match (comparison, expected) {
            (Some(comparison), Some(expected)) => quote! { #read #comparison (#expected) },
            _ => read,
        };
        Ok(match negated {
            Some(not) => quote! { #not(#test) },
            None => test,
        })
    }

    let mut conjunction = predicate(
        conditional.negated.as_ref(),
        &conditional.exposed_key,
        &conditional.access,
        conditional.comparison.as_ref(),
        conditional.expected.as_ref(),
        exposed,
    )?;
    let mut disjunctions = Vec::new();
    for (join, next) in &conditional.additional {
        let next_expression = predicate(
            next.negated.as_ref(),
            &next.exposed_key,
            &next.access,
            next.comparison.as_ref(),
            next.expected.as_ref(),
            exposed,
        )?;
        match join {
            ConditionalJoin::And(_) => {
                conjunction = quote! { (#conjunction) && (#next_expression) };
            }
            ConditionalJoin::Or(_) => {
                disjunctions.push(conjunction);
                conjunction = next_expression;
            }
        }
    }
    disjunctions.push(conjunction);
    Ok(disjunctions
        .into_iter()
        .reduce(|left, right| quote! { (#left) || (#right) })
        .expect("conditional expression always has its first predicate"))
}

/// The key a component's attribute dispatch matches on: `gap`, or `on : click`.
///
/// A namespaced attribute keeps its two halves as separate tokens — the component's `*_attr!` has one
/// arm per namespace it serves, and the member is a token the record's own dispatcher matches. The
/// member is normalized here (`on:pointer-down` becomes `on : pointer_down`) because the record's arms
/// are its Rust field names, and this is the one place a call site's spelling becomes one.
pub(crate) fn attribute_key(key: &str, attr: &riode_rsx::node::KeyedAttribute) -> syn::Result<TokenStream2> {
    let span = attr.key.span();
    let Some((namespace, member)) = riode_grammar::namespace::split(key) else {
        // `ref` is a Rust keyword, so it cannot be an identifier — and it is the spelling the ref
        // page teaches. It names the setter it always named, on every tag, instead of being the one
        // attribute a component tag refuses for a reason no author can act on.
        if key == "ref" {
            return Ok(quote! { bind_ref });
        }
        // The plain branch takes the attribute spelling too: `tab-index=` names `tab_index`, and
        // the identifier is the Rust word, not the kebab one.
        return ident_at(&key.replace('-', "_"), span);
    };
    let namespace = ident_at(namespace, span)?;
    let member = ident_at(&riode_grammar::namespace::normalize(member), span)?;
    Ok(quote! { #namespace : #member })
}

/// One word of an attribute key as an identifier, or the refusal that says why it is not one.
fn ident_at(word: &str, span: proc_macro2::Span) -> syn::Result<TokenStream2> {
    syn::parse_str::<syn::Ident>(word)
        .map(|ident| quote! { #ident })
        .map_err(|_| {
            syn::Error::new(
                span,
                format!("view!: `{word}` is not a Rust name, so no attribute can be spelled with it"),
            )
        })
}

/// The control-flow tags this DSL no longer has, with the Rust form that replaced each.
///
/// They were extractors that ran before the parser, so `<if>` never reached here and had no reason to
/// be named. It reaches here now, and `if` is a keyword: without this table the author would be told
/// that a component type `if` does not exist, which is a true sentence about the wrong problem.
fn retired_flow_tag(tag: &str) -> Option<&'static str> {
    Some(match tag {
        "if" | "else" => "`if cond { … }` / `else { … }` between children",
        "for" => "`for item in items key={…} { … }`",
        "match" | "case" => "`match scrutinee { PAT => { … } }`",
        _ => return None,
    })
}

fn is_lowercase(tag: &str) -> bool {
    tag.chars().next().is_some_and(|c| c.is_lowercase())
}

/// One tag as a Rust name: kebab is snake, the way an attribute name is normalized, and a spelling no
/// identifier can carry is refused here rather than becoming a `format_ident!` panic.
fn tag_ident_at(tag: &str, span: proc_macro2::Span) -> syn::Result<syn::Ident> {
    let word = tag.replace('-', "_");
    syn::parse_str::<syn::Ident>(&word).map_err(|_| {
        syn::Error::new(
            span,
            format!("view!: `<{tag}>` is not a Rust name, so no component can be spelled with it"),
        )
    })
}

/// The three Rust items a component tag names: the carrier whose `build()` reads its attributes, its
/// props record, and its attribute dispatch macro.
///
/// A tag's own name answers all three (`Slider` → `SliderProps`, `Slider_attr`), and a tag the table
/// ships answers them from its row — the row names the carrier, and the record beside it and the
/// dispatch at the crate root follow the same convention, which is the `#[component]` macro's. The
/// row is addressed absolutely, so a shipped component is importable the way an element is and its
/// own Rust names stay the ones its module uses.
fn component_items(tag: &str, span: proc_macro2::Span) -> syn::Result<ComponentItems> {
    let Some(row) = riode_vocabulary::tags::tag(tag) else {
        let ident = tag_ident_at(tag, span)?;
        let props = format_ident!("{}Props", ident);
        let attr = format_ident!("{}_attr", ident);
        return Ok(ComponentItems {
            carrier: quote! { #ident },
            props: quote! { #props },
            attr: quote! { #attr },
        });
    };
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let carrier: syn::Path = syn::parse_str(row.item).expect("a tag row's item is a path");
    let mut props = carrier.clone();
    let (Some(last), Some(props_last)) = (carrier.segments.last(), props.segments.last_mut())
    else {
        unreachable!("a path always has a segment")
    };
    // The dispatch stays a bare name: a `#[macro_export]` macro of the crate the expansion is
    // happening in cannot be named by path (`macro-expanded macro_export macros from the current
    // crate cannot be referred to by absolute paths`), and the caller's scope carries it — the
    // prelude exports every shipped component's dispatch, so an app imports nothing extra.
    let attr = format_ident!("{}_attr", last.ident);
    props_last.ident = format_ident!("{}Props", last.ident);
    Ok(ComponentItems {
        carrier: quote! { #primitives::#carrier },
        props: quote! { #primitives::#props },
        attr: quote! { #attr },
    })
}

/// The three items one component tag answers with, as paths the lowering can splice.
struct ComponentItems {
    carrier: TokenStream2,
    props: TokenStream2,
    attr: TokenStream2,
}

pub(crate) fn element_expr(el: &Element, flow: &FlowTables) -> syn::Result<TokenStream2> {
    let tag = node_name_string(el.name());
    if let Some(bare) = retired_flow_tag(&tag) {
        return Err(syn::Error::new_spanned(
            el.name(),
            format!("view!: `<{tag}>` is not a tag — control flow is written as {bare}"),
        ));
    }
    if tag.contains("::") {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "view!: path-qualified component tags are not supported",
        ));
    }
    let cx = EngineContext { el, flow };

    // The tag table decides for every tag the elements ship: a row that is not a component lowers as
    // an element, and the row names the item. A tag the table does not name is the caller's, and the
    // only thing a proc macro can read about it is its spelling — a lowercase tag is an element module
    // in scope (`hello::build()` and one setter per attribute), a CamelCase one is a component record.
    // That is a *convention*, stated here once; what a tag *is* is the table's answer, and this is
    // only where a tag the table knows nothing about gets read.
    if riode_vocabulary::tags::element_tag(&tag) || is_lowercase(&tag) {
        return super::generic::expand(cx);
    }

    let ComponentItems {
        carrier: tag_ident,
        props,
        attr: attr_macro,
    } = component_items(&tag, el.name().span())?;
    let mut chain = quote! { #props::builder() };
    // A component publishes its axes by declaring them; the splat belongs on the box in its body,
    // where the state lives. Accepting it here would publish a handle onto nothing.
    for attr in el.attributes() {
        if let NodeAttribute::Attribute(attr) = attr {
            let key = node_name_string(&attr.key);
            if super::generic::axes_splat_name(&key).is_some() {
                return Err(syn::Error::new_spanned(
                    &attr.key,
                    "view!: `@=axes` publishes a group onto the box that owns the state; a component \
                     tag declares its axes instead, and splats them inside its body",
                ));
            }
        }
    }
    // `@name={value}` on a component tag overrides an axis the component declares. The write goes
    // into the instance's own handle — the one the body and the router share — so the body's
    // `if @name`, a call-site arm and a tool all read the same bit.
    let mut overrides: Vec<(String, TokenStream2)> = Vec::new();
    for attr in el.attributes() {
        if let NodeAttribute::Attribute(attr) = attr {
            let key = node_name_string(&attr.key);
            if let Some(name) = super::generic::exposed_name(&key) {
                if !super::generic::is_prop_name(&name) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: exposed attribute names must be a Rust identifier after `@`, kebab or snake",
                    ));
                }
                if overrides.iter().any(|(seen, _)| seen == &name) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!("view!: exposed attribute `@{name}` is assigned more than once"),
                    ));
                }
                let value = crate::primitives::attr::attr_value_tokens(attr);
                overrides.push((name, value));
            }
        }
    }
    // T5.8 step 4: `if @name` arms on a component tag read the component's
    // axes. One handle is minted at the wrap below, handed to the builder, and
    // every arm's condition captures a clone — one mask from the call site
    // through the body to the router.
    let (axis_conditions, cond_exposed, axis_assertions) = component_axis_arms(el, &tag);
    let reads_an_axis = el.attributes().iter().any(|a| match a {
        NodeAttribute::Attribute(attr) => {
            crate::engine::generic::value_reads_axis(attr)
        }
        NodeAttribute::Conditional(cond) => cond
            .attributes
            .iter()
            .any(|nested| matches!(nested, NodeAttribute::Attribute(attr) if crate::engine::generic::value_reads_axis(attr))),
        _ => false,
    });
    let has_axis_work = !axis_conditions.is_empty() || !overrides.is_empty() || reads_an_axis;
    if has_axis_work {
        chain = quote! { #chain.axes(__caxes.clone()) };
    }
    for assertion in &axis_assertions {
        chain = quote! { #assertion #chain };
    }
    for (name, value) in &overrides {
        let write = component_axis_write(&tag, name, value);
        chain = quote! { #write #chain };
    }

    // T6.2: every component-tag attribute lowers through the component's
    // `*_attr!` dispatch macro — its arms route to the builder's setters,
    // parse string literals through the declared grammars, and gather
    // `#[prop(expand)]` bundles. The syntax and runtime bases are resolved HERE,
    // for this crate context; the dispatch body names neither.
    let core = riode_macro_support::runtime_paths::facade_ident();
    // A call-site arm on a prop the record does not serve rides the surface wrapper onto the
    // component's own root node (`PaintArm`), where the condition re-evaluates on the paint lane.
    // T6.3: string literals in arms parse through the key's grammar — the
    // element syntax base resolved HERE, for this crate context.
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let syntax_base = quote! { #primitives::group::syntax };
    for a in el.attributes() {
        match a {
            NodeAttribute::Conditional(conditional) => {
                // In place, in source order: a conditional arm is one more attribute on the
                // record, so a later arm overriding an earlier one is the same rule as
                // `key=value` twice.
                let mut fragments: Vec<TokenStream2> = Vec::new();
                component_when_entries(
                    conditional,
                    &cond_exposed,
                    None,
                    has_axis_work,
                    &syntax_base,
                    &core,
                    &attr_macro,
                    &mut fragments,
                )?;
                for fragment in fragments {
                    chain = quote! { #chain.__attr(#fragment) };
                }
            }
            NodeAttribute::Attribute(attr) => {
                let key = node_name_string(&attr.key);
                if key.starts_with('@') {
                    continue;
                }
                if let Some(kebab) = riode_grammar::spelling::kebab_spelling(&key) {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!(
                            "view!: `{key}` is not an attribute — an attribute name is kebab; \
                             write `{kebab}`"
                        ),
                    ));
                }
                if key == "children" {
                    return Err(syn::Error::new_spanned(
                        &attr.key,
                        "view!: pass children as nested RSX, not `children=`",
                    ));
                }
                crate::primitives::attr::refuse_unbraced_struct_literal(&key, attr)?;
                let key_tokens = attribute_key(&key, attr)?;
                // A painted slot on a component tag has no record to land in: it is a stage in a
                // `LayerPaint`, ordered by `(ORDER, NAME)`, not a value. It is *delivered* to the
                // component's root node as an arm that is always in force — the same delivery the
                // conditional form already uses — so the wrapper is the box that receives it and no
                // body cooperation can drop it. The word is checked against the property table here,
                // so a name that is not a slot still reaches the record's own refusal and still names
                // the tag.
                // The table is keyed by the trait's *setter* name, so the question is asked with the
                // normalized one: `fill` and a future `backdrop-blur` are one row each, and only the
                // setter is what the row is called.
                let method = crate::primitives::attr::plain_method(&key);
                if riode_vocabulary::painted(&method) {
                    let prop = format_ident!("{method}");
                    let marker = crate::engine::generic::group_marker(&prop, &key);
                    let value = crate::engine::prop_value::lower("g", &key, attr)?;
                    chain = quote! { #chain.__attr(#attr_macro!(#key_tokens = #value, painted = #marker, syntax = #syntax_base, core = #core)) };
                } else {
                    // A positional prop carries its meaning in its parentheses (`span=(2, 1)`,
                    // `at=(0, _)`), and `_` is placement's word rather than Rust's, so the value is
                    // read by the same pair grammar a `<g>` uses before it reaches the record.
                    let val = if riode_vocabulary::pair(&method) {
                        crate::engine::prop_value::lower("g", &key, attr)?
                    } else {
                        value_by_name(&key, attr)
                    };
                    chain = quote! { #chain.__attr(#attr_macro!(#key_tokens = #val, syntax = #syntax_base, core = #core)) };
                }
            }
            NodeAttribute::Block(block) => {
                // `{..bundle}`: one bundle's `Some` fields gather into the
                // component's `#[prop(expand)]` argument — later attributes win.
                let props = crate::engine::spread::spread_expr(block, "component")?;
                chain = quote! { #chain.__attr(#attr_macro!(__spread = #props, syntax = #syntax_base, core = #core)) };
            }
        }
    }
    if !el.children.is_empty() {
        // Children are built here, inline, in the caller's own scope. Deferring them into a recipe
        // would move every value the nested RSX consumes into a closure — `Data::held(inner)` becomes
        // a `FnOnce` capture and a `Children` is not `FnOnce`, so the whole form stops compiling for
        // the ordinary case. A component that wants reusable content takes `Children` and is handed it
        // explicitly instead (`content={kids}`), which is opt-in and costs nobody a move.
        let kids = children_vec(&el.children, flow)?;
        chain = quote! { #chain.children(#kids) };
    }
    if has_axis_work {
        chain = quote! {{
            let __caxes = ::riode::dsl::axis::Axes::declaring(
                <#tag_ident as ::riode::dsl::HasAxes>::AXES,
            );
            #chain
        }};
    }
    Ok(quote! { #chain.build() })
}

/// One override write for a component tag: the instance's handle, the group's bit order, and the
/// component's own declaration as the vocabulary — the same pair a read uses, so a write and a
/// condition can never disagree about whether `@name` exists.
fn component_axis_write(tag: &str, name: &str, value: &TokenStream2) -> TokenStream2 {
    let tag_ident = format_ident!("{}", tag);
    let method = format_ident!("{}", name.replace('-', "_"));
    let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
    quote! {
        const _: () = assert!(
            ::riode::dsl::axis::declares(
                <#tag_ident as ::riode::dsl::HasAxes>::AXES,
                #name_lit,
            ),
            ::std::concat!(
                "view!: this component does not declare `@",
                #name_lit,
                "` — declare it as an argument, `#[axe] ",
                #name_lit,
                ": bool`"
            )
        );
        <<#tag_ident as ::riode::dsl::AxesAccess>::Group as ::riode::dsl::axis::AxesGroup>::with(
            __caxes.clone(),
        ).#method().set(#value);
    }
}

/// A component attribute's value, with the literal table applied by **name**.
///
/// The dispatch macro on the other side parses a literal only when the component declared
/// `#[prop(grammar = …)]` for that argument, and it cannot consult the table at all — `riode-macros` sits
/// below the schema, which is why the declaration exists. This layer may: the table is a fact about
/// the *name*, so a name it routes reads the same words on a component as on an element. That is
/// what lets `<scroll>` become a component without losing `axis="y"`, and what makes a vocabulary
/// one word in one place instead of one per layer.
///
/// What is inherited is the **viewport** vocabulary and nothing else — `axis`, `overscroll`,
/// `scrollbar`, `snap` — because that is the vocabulary a component that *is* a viewport must keep.
/// Broader inheritance is a trap the table already demonstrated: `label` is an a11y row, so a
/// component with a `&'static str` label would have been handed the a11y grammar's `String`. Two
/// more exclusions are deliberate: a *size* (`w`, `h` — the prop's own type parses it, and the
/// table's `Sized` grammar answers a `Sizing`) and a namespaced key (`on:` is an event, and its
/// member list is the namespace's business, not the table's).
fn value_by_name(key: &str, attr: &riode_rsx::node::KeyedAttribute) -> TokenStream2 {
    let literal = matches!(
        crate::primitives::attr::attr_expr(attr),
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(_),
            ..
        }))
    );
    if !literal || key.contains(':') {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    let method = crate::primitives::attr::plain_method(key);
    if !riode_vocabulary::viewport_property(&method) {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    if !matches!(
        riode_vocabulary::group_grammar(&method),
        Some(riode_vocabulary::Grammar::Group)
    ) {
        return crate::primitives::attr::attr_value_tokens(attr);
    }
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let prop = format_ident!("{}", method);
    let value = crate::primitives::attr::attr_value_tokens(attr);
    quote! { #primitives::group::syntax::#prop::__prop!(#value) }
}

