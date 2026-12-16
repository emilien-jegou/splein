// Responsibility: Uniform lowering for every element tag: its item's `build()` plus attribute setters, the axes splat, and child wiring.

use super::ast::{condition_expression, node_name_string, Element, EngineContext};
use super::children::children_segments_vec;
use super::flow::FlowTables;
use super::placement::{reject_over_determined_axis, reject_unplaced_placement, stated};
use super::prop_value::lower as lower_prop_value;
use crate::primitives::attr::{attr_method, attr_method_at, attr_value_tokens, strip_braces};
use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use riode_rsx::node::{KeyedAttributeValue, Node, NodeAttribute};
use riode_vocabulary::tags;
use std::collections::HashMap;
use syn::spanned::Spanned;

fn extract_literal_str(attr: &riode_rsx::node::KeyedAttribute) -> Option<String> {
    use crate::primitives::attr::attr_expr;
    match attr_expr(attr) {
        Some(syn::Expr::Lit(syn::ExprLit {
            lit: syn::Lit::Str(s),
            ..
        })) => Some(s.value()),
        _ => None,
    }
}

/// A size attribute written as a literal — `w=24`, `w=24.0`, `w="24"`.
///
/// Read at expansion time because it is needed *while expanding*: an inline SVG body's coordinate
/// system is the box the tag states, and a value only known at run time cannot be a `viewBox`.
fn literal_size(el: &Element, name: &str) -> Option<f32> {
    use crate::primitives::attr::attr_expr;
    el.attributes().iter().find_map(|attribute| {
        let NodeAttribute::Attribute(attr) = attribute else {
            return None;
        };
        if node_name_string(&attr.key) != name {
            return None;
        }
        match attr_expr(attr)? {
            syn::Expr::Lit(syn::ExprLit { lit, .. }) => match lit {
                syn::Lit::Int(value) => value.base10_parse::<f32>().ok(),
                syn::Lit::Float(value) => value.base10_parse::<f32>().ok(),
                syn::Lit::Str(value) => value.value().parse::<f32>().ok(),
                _ => None,
            },
            _ => None,
        }
    })
}

pub(crate) fn is_group_builtin(key: &str) -> bool {
    riode_vocabulary::group_builtin(key)
}

/// Whether an attribute name is the engine's own vocabulary rather than a named prop: a flat
/// builtin, or a member of a namespace (`on:pointer-down`).
///
/// The flat namespace spellings (`on_click=`, `text_fs=`) are not here because they are retired: a
/// retired spelling is deleted, not deprecated, so there is nothing left for this to recognise.
///
/// The namespace decides a namespaced name — the property table carries no `on_*` row — so this is
/// the one place the two vocabularies are joined, and an unknown member has already been refused by
/// [`crate::primitives::attr::attr_method`] before this is asked.
pub(crate) fn is_engine_owned(key: &str) -> bool {
    let method = match attr_method(key) {
        Ok(method) => method,
        Err(_) => crate::primitives::attr::plain_method(key),
    };
    is_group_builtin(key) || is_group_builtin(&method) || riode_vocabulary::is_namespaced(key)
}

/// Whether a tag is one of the container tags, per the tag table: `<g>`, its long spelling and the
/// two flow presets share one element, one prop table and one lowering — only the main axis baked
/// into `<col>`/`<row>` differs, and the table's `AXIS_PRESET` flag is that difference.
///
/// One list, in `schema`: a tag that gained the container surface here and not there would lower its
/// children as elements but type-check its props as a container.
pub(crate) fn is_group_tag(tag: &str) -> bool {
    tags::group_tag(tag)
}

fn is_text_named_prop(key: &str) -> bool {
    key.starts_with("text_")
}

/// Whether a tag is a component: everything the element table does not name *as an element*.
///
/// The DSL reads a tag by the table, not by its spelling, so this is the same rule the lowering uses
/// to decide between an element builder and a component record — not a second opinion about it — and
/// a lowercase component is a component like any other.
pub(crate) fn is_component_tag(tag: &str) -> bool {
    !tags::element_tag(tag)
}

/// Whether a tag is one of the leaves: a node that draws itself and mounts no children.
///
/// A leaf shares the paint vocabulary with a box (a layer carries the same bundle), and nothing
/// else: it has no children to lay out and no surface to hang a material on.
fn is_leaf_tag(tag: &str) -> bool {
    tags::leaf_tag(tag)
}

/// Whether the tag table ships this tag as an element, so its item is named by the table rather than
/// by the call site.
pub(crate) fn is_builtin_element(tag: &str) -> bool {
    tags::element_tag(tag)
}

/// Refuses an attribute name written with an underscore.
///
/// `clip_x`, `thumb_fill`, `on_click` and `on:pointer_down` all resolve today and all have a taught
/// spelling one character away; the lenient one is what a generator and a Rust-minded author
/// produce, so the rule has to be the compiler's rather than a reviewer's.
fn reject_separator(name: &str, span: impl quote::ToTokens) -> syn::Result<()> {
    let Some(kebab) = riode_grammar::spelling::kebab_spelling(name) else {
        return Ok(());
    };
    Err(syn::Error::new_spanned(
        span,
        format!(
            "view!: `{name}` is not an attribute — an attribute name is kebab; write `{kebab}`"
        ),
    ))
}

fn reject_longhand(target: &str, name: &str, span: impl quote::ToTokens) -> syn::Result<()> {
    if let Some(short) = riode_vocabulary::removed_longhand(target, name) {
        return Err(syn::Error::new_spanned(
            span,
            format!("`{name}` is no longer a property; use `{short}`"),
        ));
    }
    Ok(())
}

/// Refuses a flow property on the tag that does not state an axis.
///
/// `<col>`/`<row>` are the containers that flow their children; `<g>` is a content box, so the
/// vocabulary (`gap`, `justify`, `items`, `place`, `cols`, `rows`, `content`, `wrap`, and the two
/// direction flags) is theirs alone. Stating it anywhere else is a compile error rather than a
/// silent row, which is the whole point of naming the axis on the tag.
///
/// An **axis under a condition is always legal**, on any container: the tag's own axis is the base
/// and the arm speaks over it, which is the rule every other prop follows. It is how a box whose
/// flow follows its state is written at all — `<col if @wide { row gap=40 }>` — because `gap`
/// belongs to the tag that states the axis and `<g>` refuses it.
fn reject_flow(
    target: &str,
    name: &str,
    conditional: bool,
    span: impl quote::ToTokens,
) -> syn::Result<()> {
    // The sentence is the vocabulary's, so the editor's card for the same mistake cannot be a
    // paraphrase of a rule this crate enforces and that one does not.
    if conditional && riode_vocabulary::axis_property(name) {
        return Ok(());
    }
    let riode_vocabulary::Verdict::Elsewhere(mismatch) = riode_vocabulary::accepts(target, name)
    else {
        // `Accepted`, and `Unknown` — the second is the setter lookup's to refuse, not this one's.
        return Ok(());
    };
    Err(syn::Error::new_spanned(
        span,
        format!("view!: {}", mismatch.reason(target, name)),
    ))
}

/// Refuses two partitioning rules on one main axis.
///
/// `wrap` cuts a line by *measured* size — a line takes children until the next one no longer fits —
/// and a main-axis track list cuts it by *stated* count. One axis cannot be cut two ways, and ranking
/// them is worse than refusing them: whichever ran first, the other would be a silent no-op, which is
/// exactly the trap CSS sets with `flex-wrap` under `grid-template-columns`. So the tag carries one,
/// and a track list needs no `wrap` at all — a full track line already continues onto the next line.
///
/// The cross axis is untouched: `rows` on a `<row>` states cross-axis tracks and coexists with
/// `wrap="auto"`, which is the flexbox-with-known-band-heights case.
///
/// A conditional `wrap` counts, because the two rules would still both be in the tree with one of them
/// under a condition.
fn reject_two_partitions(tag: &str, el: &Element) -> syn::Result<()> {
    let Some(main) = tags::main_track_property(tag) else {
        return Ok(());
    };
    let mut seen: Option<(&'static str, proc_macro2::Span)> = None;
    for (key, span) in partition_keys(el) {
        if key != main && key != "wrap" {
            continue;
        }
        match seen {
            Some((first, _)) if first != key => {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "view!: `<{tag}>` partitions its main axis one way: `wrap` fills a line by \
                         measured size, `{main}` cuts it by stated count. Write one — a track list \
                         already starts a new line when its tracks are full"
                    ),
                ));
            }
            Some(_) => {}
            None => seen = Some((key, span)),
        }
    }
    Ok(())
}

/// The partition keys a tag states, at the top level and inside its conditional arms.
///
/// The walk is [`stated`]'s: a spread (`{..props}`) carries keys this pass cannot read, so it states
/// neither partitioning mechanism as far as the check can tell.
fn partition_keys(el: &Element) -> Vec<(&'static str, proc_macro2::Span)> {
    stated(el)
        .into_iter()
        .filter_map(|attr| {
            let name = node_name_string(&attr.key);
            let key: &'static str = match name.as_str() {
                "wrap" => "wrap",
                "cols" => "cols",
                "rows" => "rows",
                _ => return None,
            };
            Some((key, attr.key.span()))
        })
        .collect()
}

/// Refuses the viewport vocabulary on a tag that is not a viewport.
///
/// A scroll viewport is a mode, not a tune: it clips, keeps a preload band, applies the scroll
/// damage rule and owns an offset and a rubber band. So it is `<scroll>`, and the words that only
/// mean something there (`axis`, `overscroll`, `scroll_offset_x`/`_y`) are refused elsewhere —
/// `<g scrollable>` was a box that looked like it scrolled and did not (T0.9).
fn reject_viewport(target: &str, name: &str, span: impl quote::ToTokens) -> syn::Result<()> {
    if tags::viewport_tag(target) || !riode_vocabulary::viewport_property(name) {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        span,
        format!(
            "view!: `{name}` belongs to a scroll viewport: state it on `<scroll axis=…>`, \
             not on `<{target}>`"
        ),
    ))
}

/// Refuses an event a viewport owns, because the box's own gesture already answers it.
///
/// A viewport is the one tag whose input *is* its behaviour: the wheel moves it, a drag grips it,
/// a key pages it, a click in the track jumps it. Those slots are written by the assembly, so a
/// call-site handler with the same name would be overwritten in silence — the caller's closure would
/// never run and nothing would say so. Stating it on a box *inside* the viewport is the door that
/// works (a child's handler runs before the viewport's, and its propagation decides whether the
/// viewport still sees the event), and `on:scroll` is the one that observes the result.
fn reject_viewport_gesture(
    target: &str,
    name: &str,
    span: impl quote::ToTokens,
) -> syn::Result<()> {
    if !tags::viewport_tag(target) {
        return Ok(());
    }
    let Some((namespace, member)) = riode_grammar::namespace::split(name) else {
        return Ok(());
    };
    if namespace != "on" {
        return Ok(());
    }
    let owned = [
        "click",
        "drag-end",
        "drag-start",
        "drag-step",
        "key",
        "wheel",
    ];
    if !owned.contains(&member) {
        return Ok(());
    }
    Err(syn::Error::new_spanned(
        span,
        format!(
            "view!: `{name}` is the viewport's own gesture — `<{target}>` answers it. State it on a \
             box inside the viewport, or observe where the viewport landed with `on:scroll`"
        ),
    ))
}

/// The name an `@` exposes or tests.
///
/// Kebab and snake are the same name, as they are for every other attribute (`attribute_key`,
/// `attr::plain_method` normalize the same way), so `@my-flag={on}` and `if @my_flag { … }` name one
/// binding. One function, so an assignment and a condition cannot disagree about which.
pub(crate) fn exposed_name(key: &str) -> Option<String> {
    key.strip_prefix('@').map(|name| name.replace('-', "_"))
}

/// The binding a `@=name` splat publishes, when the key is one.
///
/// `@name={v}` publishes one axis; `@=name` publishes the group the binding carries. The name is a
/// value in scope, so this returns it as written — nothing here decides which axes exist, the
/// group's own declaration does.
pub(crate) fn axes_splat_name(key: &str) -> Option<String> {
    key.strip_prefix("@=").map(ToString::to_string)
}

pub(crate) fn is_prop_name(key: &str) -> bool {
    let mut chars = key.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
}

/// The marker type one group prop is resolved through.
///
/// The table knows which names are *ours* — the painted slots (`fill`, `stroke`, `shadow`, …) that
/// live in `riode-primitives` — so those are addressed absolutely and the call site imports
/// nothing; the path goes through the runtime-path rewrite like every other generated crate path.
/// A name the table does not carry is the app's own prop (`lab-android=()`), whose marker the app
/// declares in its own scope, so that one stays the bare identifier the author's `use` resolves.
pub(crate) fn group_marker(prop: &syn::Ident, name: &str) -> TokenStream2 {
    if riode_vocabulary::group_grammar(name).is_some() {
        quote! { ::riode_primitives::props::#prop }
    } else {
        quote! { #prop }
    }
}

fn prop_name_check(prop: &syn::Ident, marker: &TokenStream2) -> TokenStream2 {
    quote! {
        const _: () = {
            const fn same_name(a: &str, b: &str) -> bool {
                let a = a.as_bytes();
                let b = b.as_bytes();
                if a.len() != b.len() {
                    return false;
                }
                let mut i = 0;
                while i < a.len() {
                    if a[i] != b[i] {
                        return false;
                    }
                    i += 1;
                }
                true
            }
            assert!(
                same_name(
                    <#marker as ::riode::dsl::PaintSlot>::NAME,
                    stringify!(#prop)
                ),
                "view!: prop marker NAME must match its tag name"
            );
        };
    }
}

#[allow(clippy::too_many_arguments)] // Recursive lowering threads one conditional arm's syntax and emission state.
fn lower_conditional_attributes(
    attributes: &[NodeAttribute],
    target: &str,
    parent_condition: Option<TokenStream2>,
    exposed: &HashMap<String, TokenStream2>,
    prop_checks: &mut Vec<TokenStream2>,
    axes_bound: bool,
    axes_splat: Option<&syn::Ident>,
) -> syn::Result<Vec<TokenStream2>> {
    let mut lowered = Vec::new();
    // One tag, many arms: every closure below owns what it reads, so it captures a clone made when
    // the arm is written. The outer `__axes` is only borrowed, and the element keeps it; the same is
    // true of a splatted group, which a read goes through by value.
    for attribute in attributes {
        match attribute {
            NodeAttribute::Attribute(attr) => {
                lowered.extend(lower_conditional_attribute(
                    attr,
                    target,
                    parent_condition.as_ref(),
                    prop_checks,
                    axes_bound,
                    axes_splat,
                )?);
            }
            NodeAttribute::Conditional(conditional) => {
                let own_condition = condition_expression(conditional, exposed)?;
                let condition = match &parent_condition {
                    Some(parent) => quote! { (#parent) && (#own_condition) },
                    None => own_condition,
                };
                lowered.extend(lower_conditional_attributes(
                    &conditional.attributes,
                    target,
                    Some(condition),
                    exposed,
                    prop_checks,
                    axes_bound,
                    axes_splat,
                )?);
            }
            NodeAttribute::Block(_) => {
                return Err(syn::Error::new_spanned(
                    attribute,
                    "view!: Rust attribute blocks are not supported inside conditional declarations",
                ));
            }
        }
    }
    Ok(lowered)
}

#[allow(clippy::too_many_arguments)] // A single arm needs the enclosing target, gate, and emitted prop checks.
fn lower_conditional_attribute(
    attr: &riode_rsx::node::KeyedAttribute,
    target: &str,
    parent_condition: Option<&TokenStream2>,
    prop_checks: &mut Vec<TokenStream2>,
    axes_bound: bool,
    axes_splat: Option<&syn::Ident>,
) -> syn::Result<Vec<TokenStream2>> {
    let mut lowered = Vec::new();
    let condition_closure = |condition: &TokenStream2| {
        let group = match axes_splat {
            Some(group) => quote! { let #group = ::core::clone::Clone::clone(&#group); },
            None => quote! {},
        };
        if axes_bound {
            quote! {{
                let __axes = ::core::clone::Clone::clone(&__axes);
                #group
                move || #condition
            }}
        } else {
            quote! { move || #condition }
        }
    };

    let key = node_name_string(&attr.key);
    reject_longhand(target, &key, &attr.key)?;
    reject_flow(target, &key, true, &attr.key)?;
    reject_viewport(target, &key, &attr.key)?;
    if key.starts_with('@') {
        return Err(syn::Error::new_spanned(
            &attr.key,
            "view!: exposed attributes cannot be declared inside a conditional",
        ));
    }
    // The setter the attribute resolves to, not the word it was written with: a
    // conditional write is a named prop on every target that has one, and `text:color`
    // and `text_color` are the same prop (`text_color`) reached two ways.
    let method = attr_method_at(attr)?;
    let is_conditional_layout =
        is_group_tag(target) && riode_vocabulary::conditional_group_property(&key).is_some();
    // A container owns the typography of the runs it holds, so an arm on one is an arm
    // on that template: `if @hovered { text:fs=30 }` re-shapes those runs when the bit
    // flips, with no rebuild. It is the only spelling too — a `<text>` declares no axes,
    // so the run cannot carry a condition of its own.
    if is_group_tag(target) && is_text_named_prop(&method) {
        let prop = format_ident!("{}", method);
        let value = lower_prop_value(target, &key, attr)?;
        let condition = parent_condition
            .as_ref()
            .ok_or_else(|| syn::Error::new_spanned(attr, "view!: missing conditional predicate"))?;
        let primitives = riode_macro_support::runtime_paths::primitives_path();
        let condition_closure = condition_closure(condition);
        lowered.push(quote! {
            .text_prop_when::<#primitives::text::props::#prop>(#condition_closure, #value)
        });
        return Ok(lowered);
    }
    if is_group_tag(target) && is_engine_owned(&key) && !is_conditional_layout {
        return Err(syn::Error::new_spanned(
            &attr.key,
            format!(
                "view!: `{key}` has no arm on `<{target}>`: a conditional write needs a \
                             setter that composes one (`GroupElement::gated`), and this name has \
                             none — write it where the natural place is, unconditionally"
            ),
        ));
    }
    if tags::text_tag(target) && !is_text_named_prop(&method) {
        return Err(syn::Error::new_spanned(
                        &attr.key,
                        format!(
                            "view!: `{key}` on `<text>` is a leaf setter, and a conditional write \
                             needs a named property: write `text:{key}=` (the same parser, the same \
                             slot, and it can be written under `if`)"
                        ),
                    ));
    }
    if !is_prop_name(&method) {
        return Err(syn::Error::new_spanned(
            &attr.key,
            "view!: conditional prop names must be snake_case Rust identifiers",
        ));
    }
    let prop = format_ident!("{}", method);
    let marker = group_marker(&prop, &method);
    if is_group_tag(target) && !is_conditional_layout {
        prop_checks.push(prop_name_check(&prop, &marker));
    }
    let value = lower_prop_value(target, &key, attr)?;
    let condition = parent_condition
        .as_ref()
        .ok_or_else(|| syn::Error::new_spanned(attr, "view!: missing conditional predicate"))?;
    if tags::text_tag(target) {
        // The marker lives in `text::props`, resolved absolutely for the same reason the
        // static path resolves it that way: the author writes the name, not the import.
        let primitives = riode_macro_support::runtime_paths::primitives_path();
        let condition_closure = condition_closure(condition);
        lowered.push(quote! {
            .prop_when::<#primitives::text::props::#prop>(#condition_closure, #value)
        });
        return Ok(lowered);
    }
    if is_group_tag(target) {
        if let Some(property) = riode_vocabulary::conditional_group_property(&key) {
            let condition_closure = condition_closure(condition);
            let method = format_ident!("{}", property.setter);
            // The setter composes the arm itself, so the arm *is* the plain assignment
            // taken under a gate: one door, and no `_when` twin to drift.
            if property.takes_value {
                lowered.push(quote! { .gated(#condition_closure, |__g| __g.#method(#value)) });
            } else {
                lowered.push(quote! { .gated(#condition_closure, |__g| __g.#method()) });
            }
            return Ok(lowered);
        }
    }
    let condition_closure = condition_closure(condition);
    lowered.push(quote! { .prop_when::<#marker>(#condition_closure, #value) });
    Ok(lowered)
}

struct AttributeScan {
    src_lit: Option<String>,
    prop_types: Vec<syn::Ident>,
    /// `@name={value}` on this tag: an override written into the tag's own axes handle, so the
    /// component body, the router and a condition all read one mask.
    axis_overrides: HashMap<String, TokenStream2>,
    /// Axis names an `if @name` condition tests that no `@name=` exposure
    /// backs: they read the tag's own axes handle (T5.8 step 3).
    axis_conditions: Vec<String>,
    /// A `@=axes` splat: the group whose handle this tag carries, and whose
    /// names its conditions read.
    axes_splat: Option<syn::Ident>,
    /// An explicit `when=bag` attribute: a call-site conditional bag the
    /// body's box applies (T5.9).
    when_binding: Option<TokenStream2>,
    /// A value that reads an axis (`w={@progress * 300.0}`): the tag has to mint its handle even
    /// with no condition and no override, because the read is a live one.
    axis_values: bool,
}

/// Whether an attribute's value reads an axis — `w={@progress * 300.0}`.
///
/// The value pass rewrote the read into a call to `axis::__riode_axis_live`, which is what makes the
/// prop live; spotting that call is how the scan learns the tag must mint its handle at all.
pub(crate) fn value_reads_axis(attr: &riode_rsx::node::KeyedAttribute) -> bool {
    attr.value().is_some_and(|value| {
        quote::quote!(#value)
            .to_string()
            .contains(crate::engine::axis_value::LIVE_MARKER)
    })
}

fn scan_attributes(tag: &str, el: &Element) -> syn::Result<AttributeScan> {
    reject_two_partitions(tag, el)?;
    reject_unplaced_placement(tag, el)?;
    reject_over_determined_axis(tag, el)?;
    let mut scan = AttributeScan {
        src_lit: None,
        prop_types: Vec::new(),
        axis_overrides: HashMap::new(),
        axis_conditions: Vec::new(),
        axes_splat: None,
        when_binding: None,
        axis_values: false,
    };
    let mut seen_props = std::collections::HashSet::new();
    for a in el.attributes() {
        if let NodeAttribute::Conditional(cond) = a {
            // An arm's own values are values too: `if @hovered { w={@progress * 2.0} }`.
            scan.axis_values |= cond.attributes.iter().any(
                |nested| matches!(nested, NodeAttribute::Attribute(attr) if value_reads_axis(attr)),
            );
            continue;
        }
        let NodeAttribute::Attribute(attr) = a else {
            continue;
        };
        scan.axis_values |= value_reads_axis(attr);
        let key = node_name_string(&attr.key);
        reject_separator(&key, &attr.key)?;
        reject_longhand(tag, &key, &attr.key)?;
        reject_flow(tag, &key, false, &attr.key)?;
        reject_viewport(tag, &key, &attr.key)?;
        if scan_special_attribute(tag, attr, &key, &mut scan)? {
            continue;
        }
        scan_property(tag, attr, &key, &mut scan, &mut seen_props)?;
    }
    collect_axis_conditions(tag, el, &mut scan.axis_conditions);
    Ok(scan)
}

fn scan_special_attribute(
    tag: &str,
    attr: &riode_rsx::node::KeyedAttribute,
    key: &str,
    scan: &mut AttributeScan,
) -> syn::Result<bool> {
    if key == "when" && is_group_tag(tag) {
        if scan.when_binding.is_some() {
            return Err(syn::Error::new_spanned(
                &attr.key,
                "view!: `when=` is assigned more than once",
            ));
        }
        scan.when_binding = Some(attr_value_tokens(attr));
        return Ok(true);
    }
    if let Some(name) = axes_splat_name(key) {
        if !is_group_tag(tag) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!("view!: `<{tag}>` declares no axes, so `@={name}` publishes nothing"),
            ));
        }
        if let Err(_not_ident) = syn::parse_str::<syn::Ident>(&name) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                "view!: `@=` names a binding in scope (`@=axes`)",
            ));
        }
        if scan.axes_splat.is_some() {
            return Err(syn::Error::new_spanned(
                &attr.key,
                "view!: one tag carries one axes group; `@=axes` is written once",
            ));
        }
        scan.axes_splat = syn::parse_str::<syn::Ident>(&name).ok();
        return Ok(true);
    }
    if let Some(name) = exposed_name(key) {
        if !is_group_tag(tag) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!("view!: `<{tag}>` declares no axes, so `@{name}=` has nothing to override"),
            ));
        }
        if !is_prop_name(&name) {
            return Err(syn::Error::new_spanned(
                    &attr.key,
                    "view!: exposed attribute names must be a Rust identifier after `@`, kebab or snake",
                ));
        }
        if scan
            .axis_overrides
            .insert(name.clone(), attr_value_tokens(attr))
            .is_some()
        {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!("view!: exposed attribute `@{name}` is assigned more than once"),
            ));
        }
        return Ok(true);
    }
    Ok(false)
}

fn scan_property(
    tag: &str,
    attr: &riode_rsx::node::KeyedAttribute,
    key: &str,
    scan: &mut AttributeScan,
    seen_props: &mut std::collections::HashSet<String>,
) -> syn::Result<()> {
    let method = attr_method_at(attr)?;
    let is_builtin = is_engine_owned(key);
    // A run's named properties are its `text_` markers, and the word that reaches one is the
    // *method*: `text:text_shadow` and `text_text_shadow` are one prop, so the check has to be on
    // the resolved name or the namespaced spelling becomes a setter call that does not exist.
    let is_named_prop =
        (is_group_tag(tag) && !is_builtin) || (tags::text_tag(tag) && is_text_named_prop(&method));
    // The name the prop is declared under is the resolved method, never the written word:
    // `my-prop=` declares `my_prop`, and `text:color=` and `text_color=` are one prop.
    let prop_name = method.clone();
    if is_named_prop {
        if !is_prop_name(&prop_name) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!(
                    "view!: `{key}` does not name a prop: a prop is a Rust identifier in kebab"
                ),
            ));
        }
        if !seen_props.insert(prop_name.clone()) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!("view!: prop `{prop_name}` is assigned more than once in this scope"),
            ));
        }
        if is_group_tag(tag) {
            scan.prop_types.push(format_ident!("{}", prop_name));
        }
    }
    if key == "src" {
        if let Some(s) = extract_literal_str(attr) {
            scan.src_lit = Some(s);
        }
    }
    Ok(())
}

/// The `if @name` conditions on this tag that no exposure backs: on a group
/// they read the tag's own axes handle, backed by the element's `AXES`.
fn collect_axis_conditions(tag: &str, el: &Element, out: &mut Vec<String>) {
    if !is_group_tag(tag) {
        return;
    }
    fn walk(cond: &riode_rsx::node::ConditionalAttribute, out: &mut Vec<String>) {
        let mut push = |key: &riode_rsx::node::NodeName| {
            let name = node_name_string(key);
            let name = match exposed_name(&name) {
                Some(n) => n,
                None => return,
            };
            if out.contains(&name) || !is_prop_name(&name) {
                return;
            }
            out.push(name);
        };
        push(&cond.exposed_key);
        for (_, next) in &cond.additional {
            push(&next.exposed_key);
        }
        for attr in &cond.attributes {
            if let NodeAttribute::Conditional(nested) = attr {
                walk(nested, out);
            }
        }
    }
    for a in el.attributes() {
        if let NodeAttribute::Conditional(cond) = a {
            walk(cond, out);
        }
    }
}

fn exclusivity_checks(prop_types: &[syn::Ident]) -> Vec<TokenStream2> {
    let mut checks = Vec::new();
    for left in 0..prop_types.len() {
        for right in (left + 1)..prop_types.len() {
            let lhs = &prop_types[left];
            let rhs = &prop_types[right];
            checks.push(quote! {
                const _: () = {
                    const fn same_group(a: &str, b: &str) -> bool {
                        let a = a.as_bytes();
                        let b = b.as_bytes();
                        if a.len() != b.len() {
                            return false;
                        }
                        let mut i = 0;
                        while i < a.len() {
                            if a[i] != b[i] {
                                return false;
                            }
                            i += 1;
                        }
                        true
                    }
                    match (
                        <#lhs as ::riode::dsl::PaintSlot>::EXCLUSIVE,
                        <#rhs as ::riode::dsl::PaintSlot>::EXCLUSIVE,
                    ) {
                        (Some(a), Some(b)) => assert!(
                            !same_group(a, b),
                            "view!: props in the same exclusive group cannot be used in one scope"
                        ),
                        _ => {}
                    }
                };
            });
        }
    }
    checks
}

fn apply_attributes(
    tag: &str,
    tag_ident: &TokenStream2,
    el: &Element,
    scan: &AttributeScan,
) -> syn::Result<(TokenStream2, Vec<TokenStream2>)> {
    // Axis conditions bind one handle per tag: the element carries it (so
    // the router writes the same mask the conditions read), and every
    // `if @axis` closure captures a clone.
    let axes_bound = !scan.axis_conditions.is_empty()
        || !scan.axis_overrides.is_empty()
        || scan.axes_splat.is_some()
        || scan.axis_values;
    let mut out = if axes_bound {
        quote! { #tag_ident::build().axes(__axes.clone()) }
    } else {
        quote! { #tag_ident::build() }
    };
    let mut conditional_prop_checks = Vec::new();
    for attribute in el.attributes() {
        out = apply_element_attribute(
            tag,
            tag_ident,
            attribute,
            scan,
            axes_bound,
            &mut conditional_prop_checks,
            out,
        )?;
    }
    if let Some(bag) = &scan.when_binding {
        out = quote! { #out.when(#bag) };
    }
    if axes_bound {
        // The handle is the group's when this tag splats one, and a minted one otherwise: a box that
        // only reads its own bits needs no group, and a box that publishes an interface reads the
        // very handle its caller writes overrides into.
        let minted = match &scan.axes_splat {
            Some(binding) => quote! {
                ::riode::dsl::axis::AxesGroup::handle(&#binding)
            },
            // No group: the handle declares the element's own vocabulary, because a handle that
            // named nothing could not be written at all — the box's `if @hovered` reads it.
            None => {
                let primitives = riode_macro_support::runtime_paths::primitives_path();
                quote! {
                    ::riode::dsl::axis::Axes::declaring(#primitives::group::AXES)
                }
            }
        };
        let writes = axis_writes(scan);
        out = quote! {{
            let __axes = #minted;
            #writes
            #out
        }};
    }
    Ok((out, conditional_prop_checks))
}

#[allow(clippy::too_many_arguments)] // Attribute application shares the element's resolved scan and output chain.
fn apply_element_attribute(
    tag: &str,
    tag_ident: &TokenStream2,
    attribute: &NodeAttribute,
    scan: &AttributeScan,
    axes_bound: bool,
    conditional_prop_checks: &mut Vec<TokenStream2>,
    out: TokenStream2,
) -> syn::Result<TokenStream2> {
    match attribute {
        NodeAttribute::Block(block) => {
            let props = super::spread::spread_expr(block, "element")?;
            Ok(quote! { (#props).apply_to(#out) })
        }
        NodeAttribute::Conditional(conditional) => {
            if !(is_group_tag(tag) || tags::text_tag(tag)) {
                return Err(syn::Error::new_spanned(
                    conditional,
                    "view!: conditional declarations are unsupported on this element",
                ));
            }
            let (exposed, axis_checks) = axis_reading(scan);
            conditional_prop_checks.extend(axis_checks);
            let lowered = lower_conditional_attributes(
                &[NodeAttribute::Conditional(conditional.clone())],
                tag,
                None,
                &exposed,
                conditional_prop_checks,
                axes_bound,
                scan.axes_splat.as_ref(),
            )?;
            Ok(lowered
                .into_iter()
                .fold(out, |chain, operation| quote! { #chain #operation }))
        }
        NodeAttribute::Attribute(attr) => apply_plain_attribute(tag, tag_ident, attr, scan, out),
    }
}

fn apply_plain_attribute(
    tag: &str,
    tag_ident: &TokenStream2,
    attr: &riode_rsx::node::KeyedAttribute,
    scan: &AttributeScan,
    mut out: TokenStream2,
) -> syn::Result<TokenStream2> {
    let key = node_name_string(&attr.key);
    if key == "when" && scan.when_binding.is_some() {
        return Ok(out);
    }
    reject_viewport_gesture(tag, &key, &attr.key)?;
    if exposed_name(&key).is_some() {
        // An override is a write into the tag's own handle, emitted with the mint below —
        // the order attributes are written in says nothing about the state they seed.
        return Ok(out);
    }
    let mut method_name = attr_method_at(attr)?;
    let is_builtin = is_engine_owned(&key);
    // `x`/`y` on a `<node>` are placement in world units, not pose: the tag table says which tag
    // means which, and the rewrite is here so the author's spelling stays the same on both. Nothing
    // else about the tag differs from a `<g>`, so this is the one name that moves.
    if tags::world_placement_tag(tag) {
        method_name = match method_name.as_str() {
            "x" => "world_x".to_string(),
            "y" => "world_y".to_string(),
            _ => method_name,
        };
    }
    if is_group_tag(tag) && !is_builtin {
        if !is_prop_name(&method_name) {
            return Err(syn::Error::new_spanned(
                &attr.key,
                format!(
                    "view!: `{key}` does not name a prop: a prop is a Rust identifier in kebab"
                ),
            ));
        }
        let prop = format_ident!("{}", method_name);
        let marker = group_marker(&prop, &method_name);
        let value = lower_prop_value(tag, &key, attr)?;
        out = quote! { #out.prop::<#marker>(#value) };
        return Ok(out);
    }
    if tags::text_tag(tag) && is_text_named_prop(&method_name) {
        // The marker is a type, and it lives in `text::props` — resolved absolutely, because a
        // bare `prop::<text_shadow>` made the author import the marker struct to write the
        // attribute at all. `view!` names the type; the author names the value.
        //
        // The name is the resolved method, not the attribute: `<text text:color=>` and
        // `<text text_color=>` are one marker, and the first one lowered to `.text_color(…)`
        // — a setter no text builder has — because this asked the spelling it was given.
        let prop = format_ident!("{}", method_name);
        let primitives = riode_macro_support::runtime_paths::primitives_path();
        let value = lower_prop_value(tag, &key, attr)?;
        out = quote! { #out.prop::<#primitives::text::props::#prop>(#value) };
        return Ok(out);
    }
    // A leaf carries the same paint bundle a box does, so a paint prop is written on it the way
    // it is written on a box — `rounded`, `blur`, `mask`, `shadow`, `transform` — and lowered the
    // same way: through the prop's marker, resolved absolutely so the author never imports one.
    // The table is the arbiter: a name with a grammar is a paint prop, and a name the engine owns
    // (`fit`, `src`, `w`, `clip`, …) keeps the leaf builder's own setter.
    if is_leaf_tag(tag)
        && !is_builtin
        && !riode_vocabulary::leaf_owned(tag, &method_name)
        && riode_vocabulary::group_grammar(&method_name).is_some()
    {
        let prop = format_ident!("{}", method_name);
        let marker = group_marker(&prop, &method_name);
        // The *container's* grammar parses the value: the paint vocabulary is the box's, so
        // `rounded=12` on an image and on a box are the same letter. A leaf tag would otherwise
        // ask its own grammar module (`img::rounded!`), which does not exist.
        let value = lower_prop_value("g", &key, attr)?;
        // Through the trait, absolutely: `prop` is a `PrimitiveBuilder` method, so the emission names
        // the trait rather than relying on the author having imported it.
        out = quote! { ::riode::dsl::PrimitiveBuilder::prop::<#marker>(#out, #value) };
        return Ok(out);
    }
    let method = format_ident!("{}", method_name);
    let val = attribute_value(tag, tag_ident, attr, scan.src_lit.as_ref())?;
    if matches!(attr.possible_value, KeyedAttributeValue::None)
        && riode_vocabulary::mode_property(&method_name)
    {
        out = quote! { #out.#method() };
    } else {
        out = quote! { #out.#method(#val) };
    }
    Ok(out)
}

fn attribute_value(
    tag: &str,
    tag_ident: &TokenStream2,
    attr: &riode_rsx::node::KeyedAttribute,
    src_lit: Option<&String>,
) -> syn::Result<TokenStream2> {
    let key = node_name_string(&attr.key);
    let key = key.as_str();
    crate::primitives::attr::refuse_unbraced_struct_literal(key, attr)?;
    if matches!(attr.possible_value, KeyedAttributeValue::None) {
        return Ok(match key {
            _ if tags::axis_preset_tag(key) => quote! {},
            _ => quote! { true },
        });
    }
    if !is_builtin_element(tag)
        && matches!(
            crate::primitives::attr::attr_expr(attr),
            Some(syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(_),
                ..
            }))
        )
    {
        let parser = format_ident!("__parse_{}", attr_method_at(attr)?);
        let value = attr_value_tokens(attr);
        return Ok(quote! { const { #tag_ident::Element::#parser(#value) } });
    }
    if let Some(s) = src_lit {
        if key == "src" {
            // A markup-bodied tag reads the file as a *document*: the markup is the value it builds
            // from, and the element parses it. Every other leaf reads bytes.
            if tags::markup_tag(tag) {
                return Ok(quote! { ::riode::include_svg!(#s) });
            }
            return Ok(quote! { ::riode::bake_src!(#s) });
        }
    }
    lower_prop_value(tag, key, attr)
}

fn append_children(
    out: TokenStream2,
    tag: &str,
    el: &Element,
    flow: &FlowTables,
) -> syn::Result<TokenStream2> {
    if el.children.is_empty() {
        return Ok(out);
    }
    // An `<svg>` body is raw markup: the document's *contents*, read verbatim (the row is `RAW_TEXT`,
    // so tag children never lower here) and wrapped in the root the parser needs. The box it is
    // measured in is the tag's own `w`/`h`, stated as literals — a document whose box is a signal has
    // no `viewBox` at build time, and inventing one would put every path in a coordinate system
    // nobody wrote.
    if tags::markup_tag(tag) {
        let body = el
            .children
            .iter()
            .filter_map(|c| match c {
                Node::RawText(r) => r.to_source_text(true),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("");
        let (w, h) = (literal_size(el, "w"), literal_size(el, "h"));
        let (Some(w), Some(h)) = (w, h) else {
            return Err(syn::Error::new(
                el.name().span(),
                "an inline `<svg>` body needs literal `w=` and `h=`: they are the document's \
                 `viewBox`, and every `d` in the body is measured in them. A document that states \
                 its own box is `<svg src=\"…\">`.",
            ));
        };
        let src = crate::preshape::inline_markup(&body, w, h, el.name().span())?;
        return Ok(quote! { #out.src(#src) });
    }
    // T5.3: a <text> with children is one paragraph. The string children
    // concatenate in source order and a <span ...> child contributes its
    // text with a style scoped to exactly the bytes it adds.
    if tags::text_tag(tag)
        && el
            .children
            .iter()
            .any(|c| matches!(c, Node::Element(e) if node_name_string(e.name()) == "span"))
    {
        return append_paragraph(out, el);
    }
    // A container tag owns the text it contains: every raw run becomes an anonymous text
    // child carrying the tag's `text:` typography, interleaved with the element children in
    // source order. Nothing is inherited — a nested element styles its own runs.
    //
    // A `{…}` child goes through `splice` rather than the child-segment path: its type
    // alone knows whether it is an element tree or text (`{items}` and `{message}` are one
    // spelling), and only this container holds the `text:` typography the run must carry.
    // Control flow stays a segment — it re-evaluates, so it cannot be resolved here.
    if is_group_tag(tag) {
        let mut chain = out;
        for child in &el.children {
            match child {
                Node::Text(t) => {
                    let content = super::interpolate::text_child(&t.value_string());
                    chain = quote! { #chain.text(#content) };
                }
                Node::Block(b) if !super::children::is_control_child(child) => {
                    let inner = match b {
                        riode_rsx::node::NodeBlock::ValidBlock(block) => {
                            super::children::refuse_frozen_branch(block)?;
                            strip_braces(block)
                        }
                        other => quote! { #other },
                    };
                    chain = quote! { #chain.child(#inner) };
                }
                other => {
                    let segment = super::children::child_segment(other, flow)?;
                    chain = quote! { #chain.push_segment(#segment) };
                }
            }
        }
        return Ok(chain);
    }
    // A portal does not own its children: they are routed through a handle, so
    // they stay segments (control flow included) and are flattened in the
    // authoring scope, where their hooks and signal reads belong.
    if tags::runtime_tag(tag) {
        let kids = children_segments_vec(&el.children, flow)?;
        return Ok(quote! { #out.child_segments(#kids) });
    }
    let has_control = el.children.iter().any(super::children::is_control_child);
    let all_text = el
        .children
        .iter()
        .all(|c| matches!(c, Node::Text(_) | Node::Block(_)));
    if all_text && !has_control {
        let mut out = out;
        for child in &el.children {
            let val = match child {
                Node::Text(t) => {
                    // A text child with `{ident}` holes is an interpolation:
                    // the tracked computed lands in the same
                    // `IntoProp<String>` slot a literal would. Hole-free
                    // literals stay `&str`.
                    super::interpolate::text_child(&t.value_string())
                }
                Node::Block(b) => match b {
                    riode_rsx::node::NodeBlock::ValidBlock(blk) => {
                        super::children::refuse_frozen_branch(blk)?;
                        strip_braces(blk)
                    }
                    other => quote! { #other },
                },
                _ => unreachable!(),
            };
            out = quote! { #out.child(#val) };
        }
        return Ok(out);
    }
    let kids = children_segments_vec(&el.children, flow)?;
    Ok(quote! { #out.child_segments(#kids) })
}

/// The Rust item a tag names, from the table: an element's module, resolved absolutely so the caller
/// imports nothing.
///
/// The base crate is a row's own fact — `<portal>` is a runtime element and every other shipped tag
/// lives with the elements — and an unnamed tag keeps its bare name, which the call site resolves.
pub(crate) fn tag_item(tag: &str) -> TokenStream2 {
    let Some(row) = tags::tag(tag) else {
        let ident = format_ident!("{}", tag);
        return quote! { #ident };
    };
    let item: syn::Path = syn::parse_str(row.item).expect("a tag row's item is a path");
    if tags::runtime_tag(tag) {
        let runtime = riode_macro_support::runtime_paths::facade_path();
        quote! { #runtime::#item }
    } else {
        let primitives = riode_macro_support::runtime_paths::primitives_path();
        quote! { #primitives::#item }
    }
}

pub(crate) fn expand(cx: EngineContext) -> syn::Result<TokenStream2> {
    let tag = node_name_string(cx.el.name());
    let tag_ident = tag_item(&tag);
    let scan = scan_attributes(&tag, cx.el)?;
    let declares = |name: &str| {
        cx.el.attributes().iter().any(|attribute| {
            matches!(
                attribute,
                NodeAttribute::Attribute(attr) if node_name_string(&attr.key) == name
            )
        })
    };
    // `from=` and `timeline=` are two halves of one declaration — the pose, and the band of the
    // reader's scrolling that drives it. Either alone is a box that does nothing, and a box that
    // silently does nothing is the hardest bug in a view: refuse it at the literal, where the
    // author can still see both attributes, instead of warning once at run time.
    if declares("from") != declares("timeline") {
        let (written, missing) = if declares("from") {
            ("`from=`", "`timeline=`")
        } else {
            ("`timeline=`", "`from=`")
        };
        return Err(syn::Error::new(
            cx.el.name().span(),
            format!(
                "view!: {written} needs {missing} — `from=\"opacity 0 y 24\"` is the pose a box \
                 starts from and `timeline=\"view entry 0% cover 40%\"` is the band of scrolling \
                 that drives it; a box with only one of the two never moves."
            ),
        ));
    }
    let mut prop_checks: Vec<TokenStream2> = scan
        .prop_types
        .iter()
        .map(|prop| prop_name_check(prop, &group_marker(prop, &prop.to_string())))
        .collect();
    prop_checks.extend(exclusivity_checks(&scan.prop_types));
    let (out, conditional_checks) = apply_attributes(&tag, &tag_ident, cx.el, &scan)?;
    let out = append_children(out, &tag, cx.el, cx.flow)?;
    prop_checks.extend(conditional_checks);
    if prop_checks.is_empty() {
        Ok(out)
    } else {
        Ok(quote! {{
            #(#prop_checks)*
            #out
        }})
    }
}

#[cfg(test)]
mod builtin_tests {
    use super::{is_engine_owned, is_group_builtin};
    use riode_vocabulary::Size;

    #[test]
    fn builtin_and_custom_properties_remain_distinct() {
        assert!(is_group_builtin(Size::W.name()));
        assert!(
            !is_group_builtin("on_click"),
            "the namespace owns the event names now"
        );
        assert!(!is_group_builtin("fill"));
        assert!(!is_group_builtin("custom_property"));
    }

    /// A namespace's flat spelling is not engine vocabulary: `on_pointer_down` is a named prop the
    /// author never declared, and the compiler says so instead of routing it to a setter.
    #[test]
    fn a_retired_flat_namespace_spelling_is_not_the_engines() {
        assert!(is_engine_owned("on:pointer-down"));
        assert!(!is_engine_owned("on_pointer_down"));
        assert!(is_engine_owned("text:fs"));
    }
}

/// The exposure map an element's conditional lowering sees: every `@name` on this tag reads the
/// tag's own axes handle.
///
/// An `if @name` condition and a `@name={value}` override are one name on one handle, so the read
/// below serves both, and the `declares` assertion below is the whole vocabulary check — a name the
/// tag does not declare fails the build, whichever of the two wrote it.
fn axis_reading(scan: &AttributeScan) -> (HashMap<String, TokenStream2>, Vec<TokenStream2>) {
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let mut exposed = HashMap::new();
    let mut checks = Vec::new();
    let mut declared: Vec<&String> = Vec::new();
    for name in scan
        .axis_conditions
        .iter()
        .chain(scan.axis_overrides.keys())
    {
        if declared.contains(&name) {
            continue;
        }
        declared.push(name);
        let name_lit = syn::LitStr::new(name, proc_macro2::Span::call_site());
        // With a splat the group *is* the assertion: `axes.progress()` does not exist unless the
        // declaration named it, which is a better error than a const scan could give.
        if scan.axes_splat.is_none() {
            checks.push(quote! {
                const _: () = assert!(
                    ::riode::dsl::axis::declares(#primitives::group::AXES, #name_lit),
                    concat!("view!: this element does not declare `@", #name_lit, "`")
                );
            });
        }
        // The read is the *declaration's* accessor, so the type comes from the DSL's own group
        // rather than from a string lookup: `<g if @hovered>` is `Axis<bool>`, and a typed name
        // compares against its declared type with no cast at the call site. A splatted group is
        // that declaration's value in scope (`@=axes`), so it answers directly.
        let method = format_ident!("{}", name.replace('-', "_"));
        let target = match &scan.axes_splat {
            Some(group) => quote! { #group.#method() },
            None => quote! {
                <#primitives::group::AxisGroup as ::riode::dsl::axis::AxesGroup>::with(__axes.clone())
                    .#method()
            },
        };
        exposed.insert(name.clone(), target);
    }
    (exposed, checks)
}

/// One write per `@name={value}` override, through the declaration's own accessor.
///
/// `set` takes the declared type, so `@hovered={2}` on a `bool` axis is a type error at the call
/// site rather than a write nothing can read; and a signal handed to it is *published*, so the
/// override can be live. The splat, when there is one, is the interface in scope.
fn axis_writes(scan: &AttributeScan) -> TokenStream2 {
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let mut writes = TokenStream2::new();
    for (name, value) in &scan.axis_overrides {
        let method = format_ident!("{}", name.replace('-', "_"));
        let target = match &scan.axes_splat {
            Some(group) => quote! { #group.#method() },
            None => quote! {
                <#primitives::group::AxisGroup as ::riode::dsl::axis::AxesGroup>::with(__axes.clone())
                    .#method()
            },
        };
        writes = quote! { #writes
            #target.set(#value);
        };
    }
    writes
}

/// Lowers one `<text>` paragraph's children into `append`/`append_span` calls.
///
/// The grammar (T5.3): string children concatenate in source order; a
/// `<span>` child carries only style attributes (`weight`, `s`, `color`,
/// `italic`) and its own string children. Selection, the caret and
/// `on_input` keep speaking byte offsets into the concatenated content —
/// A span's numeric attribute, read through the same grammar the run's own setter uses.
///
/// A literal string is the grammar's (`fw="bold"` is a weight word, `fs="13pt"` a stated point); anything else
/// is an expression whose type the cast settles, so a span and a `<text>` cannot disagree about what
/// a weight is spelled.
fn span_scalar(value: &TokenStream2, name: &str, cast: TokenStream2) -> TokenStream2 {
    let primitives = riode_macro_support::runtime_paths::primitives_path();
    let module = format_ident!("{}", name);
    if syn::parse2::<syn::LitStr>(value.clone()).is_ok() {
        quote! { #primitives::text::syntax::#module::__prop!(#value) }
    } else {
        quote! { #value #cast }
    }
}

/// spans are ranges of that same string, so none of that machinery moves.
fn append_paragraph(out: TokenStream2, el: &Element) -> syn::Result<TokenStream2> {
    use crate::primitives::attr::attr_value_tokens;

    let primitives = riode_macro_support::runtime_paths::primitives_path();
    // `on:click` is the interactive half of T5.3: the handler rides the span
    // (never the shaping cache key) and fires when a click lands on its bytes.
    const SPAN_ATTRS: &[&str] = &["fw", "fs", "color", "italic", "on:click", "selection"];
    let mut chain = out;
    for child in &el.children {
        match child {
            Node::Text(t) => {
                let raw = t.value_string();
                if raw.contains('{') {
                    return Err(syn::Error::new_spanned(
                        t,
                        "view!: a styled paragraph's runs are static; interpolate outside it",
                    ));
                }
                chain = quote! { #chain.append(#raw) };
            }
            Node::Element(span) => {
                if node_name_string(span.name()) != "span" {
                    return Err(syn::Error::new_spanned(
                        span.name(),
                        "view!: a styled paragraph's children are strings and <span> only",
                    ));
                }
                let mut style = quote! { #primitives::text::config::TextSpan::default() };
                for attr in span.attributes() {
                    let NodeAttribute::Attribute(attr) = attr else {
                        return Err(syn::Error::new_spanned(
                            attr,
                            "view!: a <span> takes plain attributes only",
                        ));
                    };
                    let key = node_name_string(&attr.key);
                    if !SPAN_ATTRS.contains(&key.as_str()) {
                        return Err(syn::Error::new_spanned(
                            &attr.key,
                            "view!: a <span> takes `fw`, `fs`, `color`, `italic`, `on:click`, or `selection`",
                        ));
                    }
                    let value = attr_value_tokens(attr);
                    style = match key.as_str() {
                        "fw" => {
                            let weight = span_scalar(&value, "fw", quote! { as u16 });
                            quote! { #style.weight(#weight) }
                        }
                        "fs" => {
                            let size = span_scalar(&value, "fs", quote! { as f32 });
                            quote! { #style.size(#size) }
                        }
                        "color" => {
                            quote! { #style.color(::riode::foundation::Color::from(#value)) }
                        }
                        "italic" => quote! {
                            #style.style(#primitives::text::fonts::FontStyle::Italic)
                        },
                        "on:click" => quote! { #style.on_click(#value) },
                        "selection" => quote! {
                            #style.selection_fill(Some(::riode::foundation::Chain::collect([
                                ::riode::foundation::Solid::new(::riode::foundation::Color::from(#value))
                            ])))
                        },
                        _ => unreachable!("checked above"),
                    };
                }
                for child in &span.children {
                    let Node::Text(t) = child else {
                        return Err(syn::Error::new_spanned(
                            child,
                            "view!: a <span> contains strings only",
                        ));
                    };
                    let raw = t.value_string();
                    if raw.contains('{') {
                        return Err(syn::Error::new_spanned(
                            t,
                            "view!: a styled paragraph's runs are static; interpolate outside it",
                        ));
                    }
                    chain = quote! {
                        #chain.append_span(#raw, #style)
                    };
                }
            }
            Node::Block(_) => {
                return Err(syn::Error::new_spanned(
                    child,
                    "view!: a styled paragraph's runs are static; interpolate outside it",
                ));
            }
            other => {
                return Err(syn::Error::new_spanned(
                    other,
                    "view!: a styled paragraph's children are strings and <span> only",
                ));
            }
        }
    }
    Ok(chain)
}
