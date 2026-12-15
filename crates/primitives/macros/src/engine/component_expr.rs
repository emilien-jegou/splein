// Responsibility: Lowers component tags, attributes, axes, and children into builder expressions.

use super::ast::{attribute_key, node_name_string, Element};
use super::children::children_vec;
use super::component_arms::{component_axis_arms, component_when_entries};
use super::component_value::{component_axis_write, value_by_name};
use super::flow::FlowTables;
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use riode_rsx::node::NodeAttribute;
use syn::spanned::Spanned;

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

pub(super) fn lower(el: &Element, flow: &FlowTables, tag: &str) -> syn::Result<TokenStream2> {
    let ComponentItems {
        carrier: tag_ident,
        props,
        attr: attr_macro,
    } = component_items(tag, el.name().span())?;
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
    let (axis_conditions, cond_exposed, axis_assertions) = component_axis_arms(el, tag);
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
        let write = component_axis_write(tag, name, value);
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
    chain = lower_attributes(
        el,
        &cond_exposed,
        has_axis_work,
        &syntax_base,
        &core,
        &attr_macro,
        chain,
    )?;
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

#[allow(clippy::too_many_arguments)] // The component tag's resolved lowering context is shared across one ordered attribute walk.
fn lower_attributes(
    el: &Element,
    cond_exposed: &std::collections::HashMap<String, TokenStream2>,
    has_axis_work: bool,
    syntax_base: &TokenStream2,
    core: &TokenStream2,
    attr_macro: &TokenStream2,
    mut chain: TokenStream2,
) -> syn::Result<TokenStream2> {
    for a in el.attributes() {
        match a {
            NodeAttribute::Conditional(conditional) => {
                // In place, in source order: a conditional arm is one more attribute on the
                // record, so a later arm overriding an earlier one is the same rule as
                // `key=value` twice.
                let mut fragments: Vec<TokenStream2> = Vec::new();
                component_when_entries(
                    conditional,
                    cond_exposed,
                    None,
                    has_axis_work,
                    syntax_base,
                    core,
                    attr_macro,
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
    Ok(chain)
}
