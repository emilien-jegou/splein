// Single responsibility: `*Props` struct generation, argument binding, and facet-based surface passthrough.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote, ToTokens};
use syn::{FnArg, ItemFn, Pat, Type};

use super::namespace;

struct Field {
    name: syn::Ident,
    ty: Type,
    optional: bool,
    default: Option<TokenStream2>,
    is_children: bool,
    /// T6.2: `#[prop(expand)]` — the call site's attributes gather into this
    /// argument's bundle. It is a *record* the component takes whole: flat keys
    /// for the first one, `namespace:member` for each one that serves a
    /// namespace.
    expand: bool,
    /// `#[prop(expand, ns = "onv2")]` — the namespace this component serves the
    /// record under, when it is not the record's own declaration.
    expand_ns: Option<String>,
    /// `#[prop(ns = "on", name = "scroll")]` — one member of a namespace the component answers
    /// without taking a record for it. The call site spells the prop `on:scroll` and nothing else.
    claim: Option<MemberClaim>,
    /// T6.3: `#[prop(grammar = …)]` — the string form's grammar for this
    /// argument; a single ident names a framework grammar module.
    grammar: Option<syn::Path>,
    /// The `T` of a `Prop<T>` argument, when that is the argument's type.
    ///
    /// A prop argument is a *binding*, not a value: the record stores the `Prop` and the body reads
    /// it where it consumes it, so a signal behind it keeps moving instead of freezing at build. Any
    /// other type stays a snapshot by construction, which is what `label: String` means.
    live: Option<Type>,
}

/// The argument names a `#[component]` cannot take, and what claims each one.
///
/// This is the component lane's half of the reserved-name table: the props builder already owns
/// these words, so an argument of the same name does not shadow anything — it generates a record
/// with two fields of one name, or two methods, and the author reads a cascade about `SurfaceProps`
/// instead of one sentence about their argument. Refusing here names the reservation.
///
/// The group lane's reservations (`when=`, `@name=`, `@=axes`, `src=`) are read before the prop path
/// by `scan_attributes`; a `<g>` prop table is framework-owned, so that lane has nothing to refuse.
fn reserved_argument(name: &str) -> Option<(&'static str, &'static str)> {
    match name {
        "key" => Some((
            "`key=` sets the element's identity",
            "rename it, or set the identity at the call site",
        )),
        "surface" => Some((
            "`surface` is the builder's paint stack, merged onto the element after the body runs",
            "rename it, or move that paint into the body",
        )),
        _ => None,
    }
}

fn parse_fields(input: &ItemFn) -> syn::Result<Vec<Field>> {
    let mut fields = Vec::new();
    for arg in &input.sig.inputs {
        let FnArg::Typed(pt) = arg else { continue };
        if pt.attrs.iter().any(|attr| attr.path().is_ident("axe")) {
            // T6.7: an `#[axe]` argument declares vocabulary; it is not a
            // prop and the body cannot read it as a value (a plain `bool`
            // would freeze at build time — the defect T5.9 removed).
            continue;
        }
        let FnArg::Typed(pt) = arg else {
            return Err(syn::Error::new_spanned(
                arg,
                "#[component] methods (self) are not supported",
            ));
        };
        let Pat::Ident(pat) = &*pt.pat else {
            return Err(syn::Error::new_spanned(
                &pt.pat,
                "#[component] arguments must be simple bindings (`name: Type`)",
            ));
        };
        let arg_name = pat.ident.clone();
        if let Some((what, how)) = reserved_argument(&arg_name.to_string()) {
            return Err(syn::Error::new_spanned(
                &arg_name,
                format!(
                    "#[component]: `{arg_name}` is reserved — {what}, so a component argument cannot \
                     carry that name ({how})"
                ),
            ));
        }

        let PropAttributes {
            default,
            expand,
            ns,
            name,
            grammar,
        } = prop_attributes(&pt.attrs)?;
        // A namespace on an `expand` argument renames the record; a namespace on any other argument
        // claims one of its members.
        let (expand_ns, claim) = match (&ns, expand) {
            (Some(namespace), true) => (Some(namespace.clone()), None),
            (Some(namespace), false) => (None, Some(member_claim(namespace, name, &arg_name)?)),
            (None, _) => (None, None),
        };

        let ty = (*pt.ty).clone();
        let is_children = arg_name == "children";
        let optional = strip_outer_option(&ty).is_some();
        let live = prop_inner_type(&ty);
        if live.is_some() && optional {
            return Err(syn::Error::new_spanned(
                &ty,
                "a `Prop<T>` argument cannot also be `Option<Prop<T>>`: the prop already carries \
                 the absent case. Write `Prop<Option<T>>` for an optional value, or give this one \
                 `#[prop(default = …)]`.",
            ));
        }
        fields.push(Field {
            name: arg_name,
            ty,
            optional,
            default,
            is_children,
            expand,
            expand_ns,
            claim,
            grammar,
            live,
        });
    }

    Ok(fields)
}

/// The four things an argument's declaration can say, read from `#[prop(...)]`.
///
/// One attribute, one place: an argument is a plain prop by default, and `expand`, `ns`, `grammar`
/// and `default` are the facts that make it something else. The retired spellings — `#[prop(expand)]`,
/// `#[prop(expand, ns = "…")]` and `#[grammar(…)]` — are refused *by name*, so a view that still writes
/// one is told the word to use instead of being told nothing.
fn prop_attributes(attrs: &[syn::Attribute]) -> syn::Result<PropAttributes> {
    let mut default = None;
    let mut expand = false;
    let mut ns = None;
    let mut name = None;
    let mut grammar = None;
    for attr in attrs {
        if attr.path().is_ident("expand") || attr.path().is_ident("grammar") {
            let spelling = match attr.path().is_ident("expand") {
                true if !matches!(attr.meta, syn::Meta::Path(_)) => "#[prop(expand, ns = \"…\")]",
                true => "#[prop(expand)]",
                false => "#[prop(grammar = …)]",
            };
            return Err(syn::Error::new_spanned(
                attr,
                format!(
                    "`#[{}]` is retired — one argument attribute says what a prop is: write `{spelling}`",
                    if attr.path().is_ident("expand") { "expand" } else { "grammar(…)" }
                ),
            ));
        }
        if !attr.path().is_ident("prop") {
            continue;
        }
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                if meta.input.peek(syn::Token![=]) {
                    let value = meta.value()?;
                    let expr: syn::Expr = value.parse()?;
                    default = Some(quote! { #expr });
                } else {
                    default = Some(quote! { ::std::default::Default::default() });
                }
                return Ok(());
            }
            if meta.path.is_ident("expand") {
                expand = true;
                return Ok(());
            }
            if meta.path.is_ident("ns") {
                let value: syn::LitStr = meta.value()?.parse()?;
                ns = Some(value.value());
                return Ok(());
            }
            if meta.path.is_ident("name") {
                let value: syn::LitStr = meta.value()?.parse()?;
                name = Some(value.value());
                return Ok(());
            }
            if meta.path.is_ident("grammar") {
                if grammar.is_some() {
                    return Err(meta.error("`grammar` may be written once per argument"));
                }
                grammar = Some(meta.value()?.parse()?);
                return Ok(());
            }
            Err(meta.error(
                "unsupported `#[prop(...)]` option; expected `default`, `expand`, `ns`, `name` or \
                 `grammar`",
            ))
        })?;
    }
    if name.is_some() && ns.is_none() {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            "`name` names the member of a namespace, so it belongs with `ns`: write \
             `#[prop(ns = \"on\", name = \"scroll\")]`",
        ));
    }
    Ok(PropAttributes {
        default,
        expand,
        ns,
        name,
        grammar,
    })
}

/// The member one prop claims: `#[prop(ns = "on")] on_scroll` is `on:scroll`.
///
/// The member is the prop's own name with the namespace and its underscore stripped, which is
/// deterministic because the namespace is written; `name = "…"` states it when the two differ.
fn member_claim(ns: &str, name: Option<String>, arg: &syn::Ident) -> syn::Result<MemberClaim> {
    // `_` is reserved: a namespace and a member are declared kebab, so a declaration that states one
    // is refused where it is written rather than producing an arm no call site could spell.
    if let Some(kebab) = riode_grammar::spelling::kebab_spelling(ns) {
        return Err(syn::Error::new(
            proc_macro2::Span::call_site(),
            format!("`ns = \"{ns}\"` — `_` is reserved in an attribute name: a namespace is one kebab word, so write `{kebab}`"),
        ));
    }
    let namespace = syn::parse_str::<syn::Ident>(ns).map_err(|_| {
        syn::Error::new(
            proc_macro2::Span::call_site(),
            format!(
                "`ns = \"{ns}\"` is not an identifier: a namespace is written before a colon \
                 (`on:scroll`), so it must be one word"
            ),
        )
    })?;
    let member_lit = match name {
        Some(name) => name,
        None => {
            let prefix = format!("{ns}_");
            let written = arg.to_string();
            let stripped = written.strip_prefix(&prefix).ok_or_else(|| {
                syn::Error::new_spanned(
                    arg,
                    format!(
                        "`{written}` does not begin with `{prefix}`, so the member it claims cannot \
                         be derived — write `#[prop(ns = \"{ns}\", name = \"…\")]`"
                    ),
                )
            })?;
            stripped.to_string()
        }
    };
    if let Some(kebab) = riode_grammar::spelling::kebab_spelling(&member_lit) {
        return Err(syn::Error::new_spanned(
            arg,
            format!(
                "`{member_lit}` is not a member name: `_` is reserved, and a member is one kebab \
                 word — write `name = \"{kebab}\"`"
            ),
        ));
    }
    let member = syn::parse_str::<syn::Ident>(&member_lit.replace('-', "_")).map_err(|_| {
        syn::Error::new_spanned(
            arg,
            format!(
                "`{member_lit}` is not a member name: a member is one kebab word (`pointer-down`)"
            ),
        )
    })?;
    Ok(MemberClaim {
        namespace,
        member,
        namespace_lit: ns.to_string(),
        member_lit,
    })
}

/// One member a component answers without a record: `#[prop(ns = "on", name = "scroll")]`.
///
/// A record's purpose is "forward the whole vocabulary to my box"; using it for one callback is why
/// a component with two unrelated callbacks had two records. A claim says the member is this prop,
/// and the call site spells it `on:scroll` — the flat name is not a second spelling, because two
/// spellings of one prop is the thing this exists to remove.
struct MemberClaim {
    namespace: syn::Ident,
    member: syn::Ident,
    namespace_lit: String,
    member_lit: String,
}

/// What `#[prop(...)]` said about one argument: the default expression, whether it is a bundle
/// taken whole, the namespace that bundle is served under, and the grammar its literal parses.
struct PropAttributes {
    default: Option<TokenStream2>,
    expand: bool,
    ns: Option<String>,
    name: Option<String>,
    grammar: Option<syn::Path>,
}

/// The axes group a component declares — `#[axe(group)] axes: ButtonAxes`.
///
/// One argument carries the interface, and it is a value in the body: the body splats it onto the
/// box that owns the state (`@=axes`), so there is no `axes` handle for the macro to inject and no
/// way to read a name the component did not declare. `#[axe] name: bool` is gone with it — a
/// vocabulary with two spellings is a vocabulary an author guesses at.
pub(crate) fn axes_group(input: &ItemFn) -> syn::Result<Option<(syn::Ident, Type)>> {
    let mut found: Option<(syn::Ident, Type)> = None;
    for arg in &input.sig.inputs {
        let FnArg::Typed(pt) = arg else { continue };
        let Some(attr) = pt.attrs.iter().find(|attr| attr.path().is_ident("axe")) else {
            continue;
        };
        let mut names_group = false;
        if !matches!(attr.meta, syn::Meta::Path(_)) {
            attr.parse_nested_meta(|meta| {
                if !meta.path.is_ident("group") {
                    return Err(meta.error(
                        "`#[axe(group)]` is the only form: one argument carrying a `#[axes]` type",
                    ));
                }
                names_group = true;
                Ok(())
            })?;
        }
        if !names_group {
            return Err(syn::Error::new_spanned(
                attr,
                "an axis is declared by its group, not one argument at a time: write \
                 `#[axe(group)] axes: ButtonAxes` against an `#[axes] struct`",
            ));
        }
        if found.is_some() {
            return Err(syn::Error::new_spanned(
                attr,
                "a component publishes one axes group; a second `#[axe(group)]` argument has no \
                 reader",
            ));
        }
        let Pat::Ident(pat) = &*pt.pat else {
            return Err(syn::Error::new_spanned(
                &pt.pat,
                "an axes group is a named argument (`axes: ButtonAxes`)",
            ));
        };
        found = Some((pat.ident.clone(), (*pt.ty).clone()));
    }
    Ok(found)
}

fn synthesize_lifetime(fields: &mut [Field]) -> bool {
    let mut has_elided = false;
    for f in fields.iter_mut() {
        if type_has_elided_lifetime(&f.ty) {
            has_elided = true;
            add_lifetime_to_type(&mut f.ty, &syn::parse_quote!('__riode_a));
        }
    }
    has_elided
}

/// The `T` of a `Prop<T>` type, when the argument is one.
fn prop_inner_type(ty: &Type) -> Option<Type> {
    let Type::Path(path) = ty else { return None };
    let last = path.path.segments.last()?;
    if last.ident != "Prop" {
        return None;
    }
    let syn::PathArguments::AngleBracketed(args) = &last.arguments else {
        return None;
    };
    args.args.iter().find_map(|arg| match arg {
        syn::GenericArgument::Type(inner) => Some(inner.clone()),
        _ => None,
    })
}

fn generate_setters(
    fields: &[Field],
    runtime: &TokenStream2,
    held: &[syn::Ident],
) -> Vec<TokenStream2> {
    let mut out = Vec::new();
    for f in fields {
        if held.contains(&f.name) {
            continue;
        }
        let (n, t) = (&f.name, &f.ty);
        if f.is_children {
            out.push(quote! { pub fn #n(mut self, v: #t) -> Self { self.#n = Some(v); self } });
            continue;
        }
        let setter = if let Some((event, callback)) = handler_event(t) {
            // A handler argument takes the closure a view would write, exactly as an element's `on:`
            // slot does. `Handler` and `Callback` are themselves closures (`Fn(&T) -> Propagation`),
            // so a stored handler passes the same bound — this door is no longer the one place a
            // caller cannot write a closure.
            let ctor = if callback {
                quote! { #runtime::input::Callback::new }
            } else {
                quote! { #runtime::input::Handler::new }
            };
            let value = if f.optional {
                quote! { ::std::option::Option::Some(#ctor(v)) }
            } else {
                quote! { #ctor(v) }
            };
            quote! {
                pub fn #n<__R: ::core::convert::Into<#runtime::__contract::Propagation> + 'static>(
                    mut self,
                    v: impl ::core::ops::Fn(&#runtime::__contract::#event) -> __R + 'static,
                ) -> Self {
                    self.#n = ::std::option::Option::Some(#value);
                    self
                }
            }
        } else if let Some(inner) = &f.live {
            quote! {
                pub fn #n(mut self, v: impl #runtime::reactive::prop::IntoProp<#inner>) -> Self {
                    self.#n = Some(#runtime::reactive::prop::IntoProp::into_prop(v));
                    self
                }
            }
        } else if f.optional {
            let inner = strip_outer_option(t).unwrap();
            if is_number_type(&inner) {
                quote! {
                    pub fn #n(mut self, v: impl #runtime::reactive::prop::IntoProp<#inner>) -> Self {
                        self.#n = Some(Some(v.into_prop().evaluate()));
                        self
                    }
                }
            } else {
                quote! {
                    pub fn #n(mut self, v: impl ::std::convert::Into<#inner>) -> Self {
                        self.#n = Some(Some(v.into()));
                        self
                    }
                }
            }
        } else if is_number_type(t) {
            quote! {
                pub fn #n(mut self, v: impl #runtime::reactive::prop::IntoProp<#t>) -> Self {
                    self.#n = Some(v.into_prop().evaluate());
                    self
                }
            }
        } else {
            quote! {
                pub fn #n(mut self, v: impl ::std::convert::Into<#t>) -> Self {
                    self.#n = Some(v.into());
                    self
                }
            }
        };
        let conditional = conditional_setter(f, runtime);
        out.push(setter);
        out.push(conditional);
    }
    out
}

/// The conditional variant of one setter: `__when_<name>` records
/// `(condition, value)` pairs evaluated at build, last match wins.
fn conditional_setter(f: &Field, runtime: &TokenStream2) -> TokenStream2 {
    let n = &f.name;
    let when = format_ident!("__when_{}", n);
    let t = &f.ty;
    if let Some((event, callback)) = handler_event(t) {
        // The handler arm's conditional twin: the same closure, gated.
        let ctor = if callback {
            quote! { #runtime::input::Callback::new }
        } else {
            quote! { #runtime::input::Handler::new }
        };
        let value = if f.optional {
            quote! { ::std::option::Option::Some(#ctor(v)) }
        } else {
            quote! { #ctor(v) }
        };
        return quote! {
            pub fn #when<__R: ::core::convert::Into<#runtime::__contract::Propagation> + 'static>(
                mut self,
                condition: impl ::core::ops::Fn() -> bool + 'static,
                v: impl ::core::ops::Fn(&#runtime::__contract::#event) -> __R + 'static,
            ) -> Self {
                self.#when.push((::std::boxed::Box::new(condition), #value));
                self
            }
        };
    }
    if f.optional {
        let inner = strip_outer_option(t).unwrap();
        if is_number_type(&inner) {
            quote! {
                pub fn #when(
                    mut self,
                    condition: impl Fn() -> bool + 'static,
                    v: impl #runtime::reactive::prop::IntoProp<#inner>,
                ) -> Self {
                    self.#when.push((
                        ::std::boxed::Box::new(condition),
                        Some(v.into_prop().evaluate()),
                    ));
                    self
                }
            }
        } else {
            quote! {
                pub fn #when(
                    mut self,
                    condition: impl Fn() -> bool + 'static,
                    v: impl ::std::convert::Into<#inner>,
                ) -> Self {
                    self.#when.push((::std::boxed::Box::new(condition), Some(v.into())));
                    self
                }
            }
        }
    } else if is_number_type(t) {
        quote! {
            pub fn #when(
                mut self,
                condition: impl Fn() -> bool + 'static,
                v: impl #runtime::reactive::prop::IntoProp<#t>,
            ) -> Self {
                self.#when.push((
                    ::std::boxed::Box::new(condition),
                    v.into_prop().evaluate(),
                ));
                self
            }
        }
    } else {
        quote! {
            pub fn #when(
                mut self,
                condition: impl Fn() -> bool + 'static,
                v: impl ::std::convert::Into<#t>,
            ) -> Self {
                self.#when.push((::std::boxed::Box::new(condition), v.into()));
                self
            }
        }
    }
}

fn generate_takes(
    fields: &[Field],
    name: &syn::Ident,
    held: &[syn::Ident],
    runtime: &TokenStream2,
) -> Vec<TokenStream2> {
    fields
        .iter()
        .filter(|f| !held.contains(&f.name))
        .map(|f| {
            let (n, comp) = (&f.name, name.to_string());
            let base = if let Some(default_expr) = &f.default {
                if f.optional {
                    quote! { self.#n.unwrap_or_else(|| ::std::option::Option::Some(#default_expr)) }
                } else if f.live.is_some() {
                    // A live prop's default is a value, so it becomes a constant binding.
                    quote! { self.#n.unwrap_or_else(|| #runtime::reactive::prop::Prop::Static(#default_expr)) }
                } else {
                    quote! { self.#n.unwrap_or_else(|| #default_expr) }
                }
            } else if f.optional {
                quote! { self.#n.unwrap_or(None) }
            } else {
                let msg = format!("{comp}: missing required prop `{n}`");
                quote! { self.#n.expect(#msg) }
            };
            if f.is_children {
                quote! { #n: #base }
            } else {
                let when = format_ident!("__when_{}", n);
                if f.live.is_some() {
                    // A live prop composes: `if @x { p=v }` is "this value while the condition
                    // holds", which is exactly `Prop::when`, so no second conditional system.
                    quote! {
                        #n: {
                            let mut value = #base;
                            for (condition, candidate) in self.#when {
                                value = value.when(condition, candidate);
                            }
                            value
                        }
                    }
                } else {
                    quote! {
                        #n: {
                            let mut value = #base;
                            for (condition, candidate) in self.#when {
                                if condition() {
                                    value = candidate;
                                }
                            }
                            value
                        }
                    }
                }
            }
        })
        .collect()
}

#[allow(clippy::too_many_lines)]
pub(crate) fn expand_props(
    input: &ItemFn,
    runtime: &TokenStream2,
    group: Option<(&syn::Ident, &Type)>,
    deferred: bool,
) -> syn::Result<Option<TokenStream2>> {
    let name = &input.sig.ident;
    let type_stem = type_stem_of(name);

    let mut fields = parse_fields(input)?;

    // T5.6: an argument named `props` typed as a positional passthrough bundle
    // (`*PositionProps`) is not a plain field — the builder fills it with
    // positional setters, and the component spreads it onto its own box.
    // T6.2: `#[prop(expand)]` marks a record the component takes whole. The **first** one owns the flat
    // surface — `{..bundle}` and a bare `key = value` — because a flat key names no namespace and
    // there is nothing to choose between two owners; every one of them answers its own namespace
    // (`on:click`), which is what lets a component take a paint bundle and an event record in one
    // breath.
    let expand_bundle = fields.iter().find(|f| f.expand);
    let expand_field = expand_bundle.map(|f| f.name.clone());
    let expand_ty = expand_bundle.map(|f| f.ty.clone());
    let served = served_namespaces(&fields)?;
    let passthrough = passthrough_field(&fields);

    let generics = lifted_generics(input, &mut fields);

    let public_props = format_ident!("{}Props", type_stem);
    let builder_name = format_ident!("{}PropsBuilder", type_stem);
    let (impl_g, ty_g, where_c) = generics.split_for_impl();

    let struct_fields = builder_field_lines(&fields);
    let direct = direct_held(passthrough.as_ref(), expand_field.as_ref());
    let builder_fields = builder_stored_lines(&fields, &direct);
    let builder_inits = builder_init_lines(&fields, &direct);
    let mut takes = generate_takes(&fields, name, &direct, runtime);
    let setters = generate_setters(&fields, runtime, &direct);
    finalize_takes(&mut takes, &direct);

    let bundle_method = bundle_apply_hook(expand_field.as_ref(), expand_ty.as_ref());

    let arg_names = fields.iter().map(|f| {
        let n = &f.name;
        quote! { props.#n }
    });
    let arg_names: Vec<TokenStream2> = arg_names.collect();
    let (axes_init, axes_builder_methods) = axes_support(runtime, group);
    let component_call = component_call(name, &arg_names, group, deferred);
    let (axes_value, surface_axes) = group_bindings(group, runtime);

    // Universal surface setters: every `#[component]` props builder carries a
    // `SurfaceProps`, and `SurfaceProps::apply` routes geometry, spacing, and
    // position onto container and leaf nodes alike — no per-tag facet table.
    let skip: Vec<String> = fields.iter().map(|f| f.name.to_string()).collect();
    let surface_setters = surface_setters(&skip, runtime);
    let geometry_gates = geometry_gate_setters(&skip, runtime);

    let wholesale_setters = wholesale_setters(passthrough.as_ref(), expand_field.as_ref(), &fields);
    let manifest = manifest_lines(&fields, runtime);
    let dispatch = attr_dispatch(
        name,
        &fields,
        expand_field.as_ref(),
        expand_ty.as_ref(),
        &direct,
        &served,
        &input.vis,
        runtime,
    );
    let claim_checks = claim_checks(&fields);

    Ok(Some(quote! {
        pub struct #public_props #ty_g #where_c {
            #(#struct_fields,)*
            pub key: ::std::option::Option<#runtime::foundation::Key>,
            pub surface: #runtime::dsl::SurfaceProps,
        }

        pub struct #builder_name #ty_g #where_c {
            #(#builder_fields,)*
            key: ::std::option::Option<#runtime::foundation::Key>,
            surface: #runtime::dsl::SurfaceProps,
            axes: #runtime::dsl::axis::AxisBits,
        }

        #(#claim_checks)*

        impl #impl_g #public_props #ty_g #where_c {
            /// The props value's entry point: the same builder, spelled
            /// `Name::props()` so a bundle reads like the element's own
            /// `g::props()`.
            pub fn props() -> #builder_name #ty_g {
                Self::builder()
            }

            pub fn builder() -> #builder_name #ty_g {
                #builder_name {
                    #(#builder_inits,)*
                    key: None,
                    surface: #runtime::dsl::SurfaceProps::new(),
                    axes: #axes_init,
                }
            }

            /// This component's own arguments, as tools read them (`roadmap/dsl.md`).
            ///
            /// A rendering of the signature rather than a second declaration: every entry is the
            /// author's own source text, so a panel can list a component's properties without a
            /// line of per-component code, and the list cannot drift from the arguments it names.
            #[allow(dead_code)]
            pub const MANIFEST: &'static [#runtime::__contract::ComponentArg] = &[#(#manifest),*];
        }

        impl #impl_g #builder_name #ty_g #where_c {
            #(#setters)*
            #(#surface_setters)*
            #(#geometry_gates)*
            #(#wholesale_setters)*

            /// Applies one attribute gathered at the call site (T6.2): the
            /// view lowers every component-tag attribute through the
            /// component's `*_attr!` dispatch macro, whose arms route to
            /// these setters and to the `#[prop(expand)]` bundle.
            pub fn __attr(self, f: impl FnOnce(Self) -> Self) -> Self {
                f(self)
            }
            #(#axes_builder_methods)*

            /// One call-site arm the record does not serve: a painted slot
            /// (`fill`, `stroke`, …). The marker is resolved absolutely, so the
            /// arm needs no import at the call site.
            ///
            /// The arm rides the surface wrapper onto this component's *root* node, composed over
            /// whatever the body stated — a painted slot is a stage in a `LayerPaint`, not a value
            /// the record can hold, and the wrapper is the one thing every component tag carries.
            /// That is also what stops the arm being accepted and dropped: no body cooperation is
            /// asked for, so none can be forgotten.
            pub fn __painted_arm<P: #runtime::dsl::PaintSlot>(
                mut self,
                condition: impl Fn() -> bool + 'static,
                args: impl #runtime::reactive::prop::IntoProp<P::Args>,
            ) -> Self {
                self.surface
                    .paint_when
                    .push(#runtime::dsl::PaintArm::of::<P>(condition, args));
                self
            }

            pub fn key(mut self, k: impl Into<#runtime::foundation::Key>) -> Self {
                self.key = Some(k.into()); self
            }


            #bundle_method

            pub fn build(self) -> #runtime::__contract::Element {
                let mut __surface = self.surface;
                #surface_axes
                let props = #public_props { #(#takes,)* key: self.key, surface: __surface };
                #axes_value
                let el = #runtime::dsl::component::IntoElement::into_element(#component_call);
                let el = props.surface.apply(el);
                match props.key {
                    Some(__k) => #runtime::__contract::Element::with_key(el, __k),
                    None => el,
                }
            }
        }
        #dispatch
    }))
}

/// The wholesale setters for held-direct bundles (T6.2): a caller may pass
/// a `#[prop(expand)]` bundle (or the positional passthrough) as one value
/// instead of flat attributes — the bundle argument is still an ordinary
/// value slot.
fn wholesale_setters(
    passthrough: Option<&syn::Ident>,
    expand_bundle: Option<&syn::Ident>,
    fields: &[Field],
) -> Vec<TokenStream2> {
    [passthrough, expand_bundle]
        .into_iter()
        .flatten()
        .filter_map(|name| fields.iter().find(|f| &f.name == name))
        .map(|f| {
            let (n, t) = (&f.name, &f.ty);
            quote! {
                pub fn #n(mut self, value: #t) -> Self { self.#n = value; self }
            }
        })
        .collect()
}

/// The `#[prop(expand)]` bundle's apply hook (T6.2): the dispatch macro's forwarding arm hands the
/// bundle to a caller-supplied closure. The field's type is the author's own declaration, so the
/// closure — compiled at the view's crate — may touch its fields.
fn bundle_apply_hook(expand_field: Option<&syn::Ident>, expand_ty: Option<&Type>) -> TokenStream2 {
    match (expand_field, expand_ty) {
        (Some(field), Some(ty)) => quote! {
            /// Applies one closure to the `#[prop(expand)]` bundle (T6.2).
            pub fn __bundle(mut self, f: impl FnOnce(&mut #ty)) -> Self {
                f(&mut self.#field);
                self
            }
        },
        _ => quote! {},
    }
}

/// The group the body receives, and the handle the wrapper installs on the tag's own node.
///
/// The body's group is the call site's minted handle when there is one, the group's own otherwise (a
/// component built directly in a test still has a handle to splat). The installed handle is what
/// gives `ref={handle}` something to address; a component that declares no group hands nothing — an
/// empty store on the node would answer `false` to a name nobody declared.
fn group_bindings(
    group: Option<(&syn::Ident, &Type)>,
    runtime: &TokenStream2,
) -> (TokenStream2, TokenStream2) {
    match group {
        Some((ident, ty)) => (
            quote! {
                let #ident = <#ty as #runtime::dsl::axis::AxesGroup>::with(self.axes.handle.clone());
            },
            quote! { __surface.axes = ::std::option::Option::Some(self.axes.handle.clone()); },
        ),
        None => (quote! {}, quote! {}),
    }
}

/// One assert per record and claimed member: a member is declared once.
///
/// The component cannot read a record's fields — the record is another crate's type — so the check
/// is a `const` over what the record publishes (`NS`, `MEMBERS`) and what the argument claims. It is
/// emitted here, beside the props record, because this is the only expansion that sees both lists.
///
/// A record served under another name (`#[prop(expand, ns = "on2")]`) is compared under that name, so
/// an override that moves the namespace away from the claim is not a false positive.
fn claim_checks(fields: &[Field]) -> Vec<TokenStream2> {
    let records: Vec<(&Type, &Option<String>)> = fields
        .iter()
        .filter(|field| field.expand)
        .map(|field| (&field.ty, &field.expand_ns))
        .collect();
    let mut checks = Vec::new();
    for field in fields.iter().filter(|field| field.claim.is_some()) {
        let Some(claim) = &field.claim else { continue };
        let prop = &field.name;
        for (ty, renamed) in &records {
            let Type::Path(path) = ty else { continue };
            // A generic record's consts would need its parameters in scope, which this item does not
            // have; the check is worth exactly nothing if it cannot be written, and a silent skip is
            // the honest answer for a component the author already made generic.
            if path.qself.is_some()
                || path
                    .path
                    .segments
                    .iter()
                    .any(|segment| !matches!(segment.arguments, syn::PathArguments::None))
            {
                continue;
            }
            let namespace = match renamed {
                Some(namespace) => quote! { ::std::option::Option::Some(#namespace) },
                None => quote! { <#ty>::NS },
            };
            let (ns_lit, member_lit) = (&claim.namespace_lit, &claim.member_lit);
            checks.push(quote! {
                const _: () = {
                    const fn same_word(a: &str, b: &str) -> bool {
                        let (a, b) = (a.as_bytes(), b.as_bytes());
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
                    const fn has_member(list: &[&str], member: &str) -> bool {
                        let mut i = 0;
                        while i < list.len() {
                            if same_word(list[i], member) {
                                return true;
                            }
                            i += 1;
                        }
                        false
                    }
                    let twice = match #namespace {
                        ::std::option::Option::Some(ns) => {
                            same_word(ns, #ns_lit) && has_member(<#ty>::MEMBERS, #member_lit)
                        }
                        ::std::option::Option::None => false,
                    };
                    assert!(!twice, ::std::concat!(
                        "`", #ns_lit, ":", #member_lit, "` is claimed twice — `",
                        ::std::stringify!(#ty), "` declares a `", #member_lit,
                        "` member and the argument `", ::std::stringify!(#prop),
                        "` claims the same one; one member, one declaration"
                    ));
                };
            });
        }
    }
    checks
}

/// The component's attribute dispatch (T6.2/T6.3): `key = value` routes to
/// the builder's own setters — no conversion is duplicated — with string
/// literals parsed through the argument's declared grammar first. `__spread`
/// forwards a bundle value into the `#[prop(expand)]` argument. The terminal arm
/// is a named error, never a pass-through. `syntax` (the elements grammar
/// base) and `core` (the runtime path) are resolved by the calling `view!`,
/// so this body names no workspace path of its own.
#[allow(clippy::too_many_arguments)]
fn attr_dispatch(
    name: &syn::Ident,
    fields: &[Field],
    expand_field: Option<&syn::Ident>,
    expand_ty: Option<&Type>,
    held: &[syn::Ident],
    served: &[namespace::Served],
    _use_vis: &syn::Visibility,
    runtime: &TokenStream2,
) -> TokenStream2 {
    let macro_name = format_ident!("{}_attr", name);
    let name_str = name.to_string();
    let mut arms: Vec<TokenStream2> = arms_the_body_owns(name_str.as_str());
    append_declared_field_arms(&mut arms, fields, held, &name_str);
    append_surface_arms(&mut arms, runtime, &name_str);
    append_bundle_arms(&mut arms, expand_field, expand_ty);
    arms.push(namespace::arms(name, served));
    append_painted_and_unknown_arms(&mut arms, &name_str);
    quote! {
        #[doc = "The component's attribute dispatch (T6.2): `key = value` routes to the builder's setters; string literals parse through the declared grammars. `syntax` and `core` are resolved by the calling `view!`."]
        #[doc(hidden)]
        #[macro_export]
        macro_rules! #macro_name {
            #(#arms)*
        }
        #[doc(hidden)]
        #[allow(unused_imports)]
        pub(crate) use #macro_name;
    }
}

/// How a string literal reaches one argument's setter.
#[derive(Clone)]
enum Lowering {
    /// The literal is the value, as written.
    Plain,
    /// The literal goes through the argument's declared grammar, which lowers to the argument's type.
    Value(TokenStream2),
    /// A framework grammar on a plain argument: it lowers to the optional form, so there is nothing
    /// it can hand a `&'static str` or a `f32`. The path is carried so the refusal can name it.
    Refuse(String),
}

/// The grammar an argument declares, read as the lowering its literal takes.
///
/// A framework grammar (a single ident) names a module whose `__prop!` answers the *optional* form —
/// that is how a framework grammar spells "not stated" — so it serves `Option<_>` and nothing else.
/// Any path with a `::` is a macro the argument's author wrote, and lowers to whatever that argument
/// holds.
fn lowering(field: &Field) -> Lowering {
    let Some(grammar) = &field.grammar else {
        return Lowering::Plain;
    };
    if grammar.segments.len() > 1 {
        return Lowering::Value(quote! { #grammar!($v) });
    }
    if field.optional {
        return Lowering::Value(quote! { $syntax::#grammar::__prop!($v) });
    }
    Lowering::Refuse(grammar.to_token_stream().to_string())
}

fn append_declared_field_arms(
    arms: &mut Vec<TokenStream2>,
    fields: &[Field],
    held: &[syn::Ident],
    name_str: &str,
) {
    for field in fields {
        if field.is_children {
            continue;
        }
        let f = &field.name;
        // A claimed member is spelled through its namespace and nowhere else: the flat name is the
        // prop's Rust name, not a second attribute, so its arms are not emitted at all.
        if let Some(claim) = &field.claim {
            let (namespace, member) = (&claim.namespace, &claim.member);
            let ns_lit = &claim.namespace_lit;
            let member_lit = &claim.member_lit;
            arms.push(quote! {
                (#namespace : #member = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                    |__b| __b.#f($v)
                };
            });
            arms.push(quote! {
                (#namespace : #member = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                    ::core::compile_error!(::core::concat!(
                        "view!: `", #ns_lit, ":", #member_lit, "` is a callback the component holds, \
                         not a value an arm can compose — write it unconditionally"
                    ))
                };
            });
            // The flat name is the prop's Rust name, not a second attribute: naming it says which
            // member it is, instead of leaving the author to read a bundle error.
            let f_lit = riode_grammar::spelling::kebab(&f.to_string());
            arms.push(quote! {
                (#f = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                    ::core::compile_error!(::core::concat!(
                        "view!: `", #f_lit, "` is not an attribute of ", #name_str,
                        " — the argument claims the member `", #ns_lit, ":", #member_lit, "`"
                    ))
                };
            });
            continue;
        }
        let lowered = lowering(field);
        match &lowered {
            Lowering::Plain => {}
            Lowering::Value(value) => {
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path, core = $core:ident) => {
                        |__b| __b.#f(#value)
                    };
                });
            }
            Lowering::Refuse(grammar) => {
                let f_lit = riode_grammar::spelling::kebab(&f.to_string());
                arms.push(quote! {
                    (#f = $v:literal, syntax = $syntax:path, core = $core:ident) => {
                        ::core::compile_error!(::core::concat!(
                            "view!: `", #f_lit, "` parses through the framework grammar `", #grammar,
                            "`, which lowers to the optional form — declare the argument `Option<_>`, \
                             or name a macro of your own"
                        ))
                    };
                });
            }
        }
        // Every argument has a plain setter arm; the grammar's literal arm
        // above shadows it for string literals only.
        arms.push(quote! {
            (#f = $v:expr, syntax = $syntax:path, core = $core:ident) => { |__b| __b.#f($v) };
        });
        // The conditional form of the same arm: the record's own `__when_<f>`
        // pairs the value with the condition, so a call-site arm reaches the
        // prop the component declared instead of a bag its box never reads.
        if field.is_children || held.contains(f) {
            continue;
        }
        let when = format_ident!("__when_{}", f);
        match &lowered {
            Lowering::Plain => {}
            Lowering::Value(value) => {
                arms.push(quote! {
                    (#f = $v:literal, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                        |__b| __b.#when($c, #value)
                    };
                });
            }
            Lowering::Refuse(_) => {}
        }
        arms.push(quote! {
            (#f = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                |__b| __b.#when($c, $v)
            };
        });
    }
}

fn append_surface_arms(arms: &mut Vec<TokenStream2>, runtime: &TokenStream2, name_str: &str) {
    // The surface names whose slot carries an arm: the record's own `__when_<name>` states it for as
    // long as the condition holds and states nothing at all when it does not, which is what keeps the
    // component's own declaration intact.
    for (name, _, _, gate) in geometry_setter_defs(runtime) {
        if gate == Gate::None {
            continue;
        }
        let setter = format_ident!("__when_{}", name);
        let ident = format_ident!("{}", name);
        arms.push(quote! {
            (#ident = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                |__b| __b.#setter($c, $v)
            };
        });
    }
    // The surface table: the arms call the very setters the builder has, so
    // no conversion is written twice.
    for (setter, _, _, gate) in geometry_setter_defs(runtime) {
        let ident = format_ident!("{}", setter);
        arms.push(quote! {
            (#ident = $v:expr, syntax = $syntax:path, core = $core:ident) => { |__b| __b.#ident($v) };
        });
        if gate != Gate::None {
            continue;
        }
        // A message that names a slot names it the way a view writes it: an attribute is kebab, and
        // a refusal that prints the Rust setter teaches the spelling it just refused.
        let spelled = riode_grammar::spelling::kebab(setter);
        let message = if setter == "bind_ref" {
            format!(
                "view!: `if @axis {{ {spelled}=… }}` on a `{name_str}` tag: a ref binds a *handle* to \
                 the box, and a handle is an identity rather than a value — it is written \
                 unconditionally"
            )
        } else {
            format!(
                "view!: `if @axis {{ {spelled}=… }}` on a `{name_str}` tag: `{spelled}` is not a value \
                 the component's box can hold while a condition holds. Take a prop the component can \
                 see, and write the condition where the box is"
            )
        };
        let refusal = syn::LitStr::new(&message, proc_macro2::Span::call_site());
        arms.push(quote! {
            (#ident = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                ::core::compile_error!(#refusal)
            };
        });
    }
}

fn append_bundle_arms(
    arms: &mut Vec<TokenStream2>,
    expand_field: Option<&syn::Ident>,
    expand_ty: Option<&Type>,
) {
    arms.push(quote! {
        (key = $v:expr, syntax = $syntax:path, core = $core:ident) => { |__b| __b.key($v) };
    });
    for wholesale in [expand_field] {
        let Some(f) = wholesale else { continue };
        arms.push(quote! {
            (#f = $v:expr, syntax = $syntax:path, core = $core:ident) => { |__b| __b.#f($v) };
        });
    }
    if let (Some(field), Some(ty)) = (expand_field, expand_ty) {
        let _ = field;
        let bundle_macro = namespace::bundle_attrs_ident(ty);
        arms.push(quote! {
            (__spread = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                |__b| __b.__bundle(|__p| $v.gather_into(__p))
            };
            ($key:ident = $v:expr, syntax = $syntax:path, core = $core:ident) => {
                |__b| __b.__bundle(#bundle_macro!($key = $v, syntax = $syntax, core = $core))
            };
        });
    }
}

fn append_painted_and_unknown_arms(arms: &mut Vec<TokenStream2>, name_str: &str) {
    // Unknown attributes are a compile error, not a runtime panic: a paint
    // marker (or any other name) on a component that carries no bundle for
    // it is an authoring mistake the call site can see (T5.6's rejection).
    // The marker arrives from the `view!` that wrote the arm: its output goes through the
    // runtime-path rewrite, so the painted slot resolves in the caller's crate without an import.
    arms.push(quote! {
        ($key:ident = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
            |__b| __b.__painted_arm::<$marker>($c, $v)
        };
    });
    // The same slot written without a condition: an arm that is always in force, so `fill=` on a
    // component tag is the delivery `if @hovered { fill=… }` already had — the wrapper's root node,
    // composed over whatever the body stated. The caller (`view!`) sends this shape only for a name
    // the property table carries as a painted slot, so an unknown attribute still reaches the
    // refusal below and still names the tag.
    arms.push(quote! {
        ($key:ident = $v:expr, painted = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
            |__b| __b.__painted_arm::<$marker>(|| true, $v)
        };
    });
    arms.push(quote! {
        ($key:tt = $v:tt, syntax = $syntax:path, core = $core:ident) => {
            ::core::compile_error!(::core::concat!(
                "`", ::core::stringify!($key), "` is not an attribute of ", #name_str
            ))
        };
    });
}

/// The arms a component tag refuses because the *box* owns the name, not the caller.
///
/// A component tag's surface is the setter table beside this function: size, margin, pose, the
/// absolute mode. Everything else a `<g>` states about its own inside — inner spacing, its flow, how
/// its children sit against it — belongs to the box the body writes, and a call site that could state
/// it would be stating a layout the component cannot see. The owner's call (2026-12-08) is that the
/// asymmetry stays: `<Panel m=4>` is a margin the caller owns, `<Panel p=4>` is not a spacing it does.
///
/// The list is the *complement* of the surface table, which is why it lives here: this macro owns the
/// table, and the lowering cannot answer the question (it has the property table, where `p` and `w`
/// are both names a box owns).
///
/// These arms come first, so one of them wins over a declared prop of the same name. A component that
/// declares `p` therefore keeps its unconditional setter (`<Panel p=4>`) and loses only the arm —
/// which is the shape the refusal describes.
fn arms_the_body_owns(tag: &str) -> Vec<TokenStream2> {
    // The list and the reason each name is on it are the attribute table's: this macro formats a
    // refusal, it does not classify the vocabulary. A name the table moves off this list reaches a
    // call site the same day, instead of staying refused by a copy nobody remembered.
    super::surface_table::BODY_OWNED
        .iter()
        .map(|(name, what)| {
            let ident = format_ident!("{name}");
            // The arm's pattern is the Rust name; what the author reads is the attribute spelling.
            let spelled = riode_grammar::spelling::kebab(name);
            let message = format!(
                "view!: `if @axis {{ {spelled}=… }}` on a `{tag}` tag: `{spelled}` is {what}, and inner \
                 geometry is the box the body writes — a call site states the surface it owns \
                 (`w`, `h`, `m`*, `x`, `y`, `z`, `absolute`), a declared prop, a painted slot, or an \
                 `on:` event. Write the condition where the box is written"
            );
            let refusal = syn::LitStr::new(&message, proc_macro2::Span::call_site());
            quote! {
                (#ident = $v:expr, when = $c:expr, marker = $marker:ty, syntax = $syntax:path, core = $core:ident) => {
                    ::core::compile_error!(#refusal)
                };
            }
        })
        .collect()
}

/// The namespaces this component answers, one per `#[prop(expand)]` argument.
///
/// An argument serves its own name (`#[prop(expand)] on: Listener` serves `on`) unless the component
/// renames it (`#[prop(expand, ns = "onv2")]`), and two arguments serving one namespace is refused here:
/// a call site could not say which record it meant, and the dispatch macro would silently pick the
/// first.
fn served_namespaces(fields: &[Field]) -> syn::Result<Vec<namespace::Served>> {
    let mut served: Vec<namespace::Served> = Vec::new();
    for field in fields.iter().filter(|field| field.expand) {
        let namespace = field
            .expand_ns
            .clone()
            .unwrap_or_else(|| field.name.to_string());
        if served.iter().any(|entry| entry.namespace == namespace) {
            return Err(syn::Error::new_spanned(
                &field.name,
                format!(
                    "#[component]: `{namespace}:` is served by two #[prop(expand)] arguments — one namespace, one record"
                ),
            ));
        }
        served.push(namespace::Served {
            namespace,
            renamed: field.expand_ns.is_some(),
            ty: field.ty.clone(),
        });
    }
    Ok(served)
}

/// The fixed surface-setter table every component builder shares. `skip`
/// omits names that collide with the component's own typed props.
type SetterDef = (
    &'static str,
    TokenStream2,
    Box<dyn Fn(TokenStream2) -> TokenStream2>,
    Gate,
);

/// How a surface name carries an arm (`if @axis { m=8 }`), which is a property of the *slot*.
///
/// `Size` and `Arm` differ in where the base comes from: a size's base is whatever the component's own
/// body stated, which the reconcile can only capture, so `w` hands the node a gated rule
/// (`width_when`); every other name states a value over the caller's own base, so the arm composes the
/// prop itself (`SurfaceProps::gated`). `None` is a name with no live slot — `absolute` is a mode, and
/// `bind_ref` is a ref — and the dispatch refuses its conditional form by name.
#[derive(Clone, Copy, PartialEq)]
enum Gate {
    None,
    Size,
    Arm,
}

/// The surface's setters: the *bodies* only, because a write is code and code cannot live in the
/// attribute table. The names are the table's — `surface_tests` asserts this list and
/// `super::surface_table::SURFACE` are one list both ways — so a slot the vocabulary adds
/// or drops fails the build here instead of becoming a setter nobody can write.
fn geometry_setter_defs(runtime: &TokenStream2) -> Vec<SetterDef> {
    // `Sizing` rather than `Size`, so a surface element takes `w=clamp(280, "fill", 600)` like a
    // group and a leaf do; `Size` and `f32` still convert into it.
    let size = quote! { impl #runtime::reactive::prop::IntoProp<#runtime::__contract::Sizing> };
    let px = quote! { impl #runtime::dsl::prop::Px };
    let f32_p = quote! { impl #runtime::reactive::prop::IntoProp<f32> };
    let i32_p = quote! { impl #runtime::reactive::prop::IntoProp<i32> };
    let margin_all = runtime.clone();
    let margin_x = runtime.clone();
    let margin_y = runtime.clone();
    let margin_top = runtime.clone();
    let margin_right = runtime.clone();
    let margin_bottom = runtime.clone();
    let margin_left = runtime.clone();
    // Every body writes through `__s`, the surface the setter is applied to: the plain setter hands it
    // `self.surface`, and the gated one hands it the same surface with a condition in force, so a name
    // gains a conditional form without a second body to drift.
    vec![
        (
            "w",
            size.clone(),
            Box::new(|v| quote! { __s.width = Some(#v.into_prop()); }),
            Gate::Size,
        ),
        (
            "h",
            size.clone(),
            Box::new(|v| quote! { __s.height = Some(#v.into_prop()); }),
            Gate::Size,
        ),
        (
            "m",
            px.clone(),
            Box::new(
                move |v| quote! { __s.merge_margin(#margin_all::prelude::Margin::all(#v.px())); },
            ),
            Gate::Arm,
        ),
        (
            "mx",
            px.clone(),
            Box::new(move |v| quote! { __s.merge_margin(#margin_x::prelude::Margin::x(#v.px())); }),
            Gate::Arm,
        ),
        (
            "my",
            px.clone(),
            Box::new(move |v| quote! { __s.merge_margin(#margin_y::prelude::Margin::y(#v.px())); }),
            Gate::Arm,
        ),
        (
            "mt",
            px.clone(),
            Box::new(
                move |v| quote! { __s.merge_margin(#margin_top::prelude::Margin::top(#v.px())); },
            ),
            Gate::Arm,
        ),
        (
            "mr",
            px.clone(),
            Box::new(
                move |v| quote! { __s.merge_margin(#margin_right::prelude::Margin::right(#v.px())); },
            ),
            Gate::Arm,
        ),
        (
            "mb",
            px.clone(),
            Box::new(
                move |v| quote! { __s.merge_margin(#margin_bottom::prelude::Margin::bottom(#v.px())); },
            ),
            Gate::Arm,
        ),
        (
            "ml",
            px.clone(),
            Box::new(
                move |v| quote! { __s.merge_margin(#margin_left::prelude::Margin::left(#v.px())); },
            ),
            Gate::Arm,
        ),
        (
            "absolute",
            quote! { impl #runtime::reactive::prop::IntoProp<bool> },
            Box::new(|v| quote! { __s.set_absolute(#v); }),
            // A mode has no identity value, so the arm's slot is `Prop<Option<Position>>`: an inert arm
            // states nothing and the box keeps the mode its own body wrote.
            Gate::Arm,
        ),
        (
            "x",
            f32_p.clone(),
            Box::new(|v| quote! { __s.set_x(#v); }),
            Gate::Arm,
        ),
        (
            "y",
            f32_p.clone(),
            Box::new(|v| quote! { __s.set_y(#v); }),
            Gate::Arm,
        ),
        (
            "z",
            i32_p.clone(),
            Box::new(|v| quote! { __s.set_z(#v); }),
            Gate::Arm,
        ),
        (
            "bind_ref",
            quote! { impl Into<#runtime::dsl::RefTarget> },
            Box::new(|v| quote! { __s.bind_ref(#v); }),
            Gate::None,
        ),
    ]
}

fn surface_setters(skip: &[String], runtime: &TokenStream2) -> Vec<TokenStream2> {
    // T6.8: flat positional attributes on a component tag route to the
    // SURFACE (`w=280` on `<Card>` is surface, not bundle) — the surface keeps the geometry table
    // and the refs. Events are not here: the `on:` namespace is the element layer's, and a
    // component declares the members it answers with a record (`#[prop(expand)] on: Listener`).
    geometry_setter_defs(runtime)
        .into_iter()
        .filter(|(name, _, _, _)| !skip.iter().any(|s| s == name))
        .map(|(name, ty, apply, _)| {
            let ident = format_ident!("{}", name);
            let applied = apply(quote! { #ident });
            quote! {
                pub fn #ident(mut self, #ident: #ty) -> Self {
                    let __s = &mut self.surface;
                    #applied
                    self
                }
            }
        })
        .collect()
}

/// The gated half of the surface table: `if @axis { m=8 }` on a component tag.
///
/// One entry per name the *slot* can carry (`Gate`), generated from the same bodies the plain setters
/// use — a `__s` receiver is the whole of the extra machinery — so a name gains a conditional form by
/// being tagged, not by growing a second body.
///
/// The two kinds differ in where the base lives. A size's base is what the component's own body stated,
/// which only the reconcile can capture, so `w` hands the node a gated rule and an inert arm writes the
/// base instead of the arm. Every other name states a value over the caller's base, so the arm composes
/// the prop and an inert arm contributes the slot's identity — `Margin::ZERO` for a part, `0` for a
/// translation, which are exactly the values that state nothing.
fn geometry_gate_setters(skip: &[String], runtime: &TokenStream2) -> Vec<TokenStream2> {
    let sizing = quote! { impl #runtime::reactive::prop::IntoProp<#runtime::__contract::Sizing> };
    geometry_setter_defs(runtime)
        .into_iter()
        .filter(|(name, _, _, gate)| *gate != Gate::None && !skip.iter().any(|s| s == name))
        .map(|(name, ty, apply, gate)| {
            let ident = format_ident!("__when_{}", name);
            let param = format_ident!("{}", name);
            if gate == Gate::Size {
                // The two size slots are the ones whose base only the reconcile can capture, and they
                // are spelled out (`width_when`) rather than derived, because `w_when` is nobody's word.
                let slot = match name {
                    "w" => format_ident!("width_when"),
                    _ => format_ident!("height_when"),
                };
                return quote! {
                    pub fn #ident(
                        mut self,
                        condition: impl ::core::ops::Fn() -> bool + 'static,
                        #param: #sizing,
                    ) -> Self {
                        self.surface.#slot = Some(#runtime::dsl::SurfaceGate {
                            active: ::std::rc::Rc::new(condition),
                            value: #param.into_prop(),
                        });
                        self
                    }
                };
            }
            let applied = apply(quote! { #param });
            quote! {
                pub fn #ident(
                    mut self,
                    condition: impl ::core::ops::Fn() -> bool + 'static,
                    #param: #ty,
                ) -> Self {
                    let __condition: ::std::rc::Rc<dyn ::core::ops::Fn() -> bool> =
                        ::std::rc::Rc::new(condition);
                    self.surface = ::core::mem::take(&mut self.surface)
                        .gated(__condition, |__s| { #applied });
                    self
                }
            }
        })
        .collect()
}

/// The event a `Handler<…>`/`Callback<…>` argument reads, and which of the two it is.
///
/// The same rule the `#[derive(Props)]` half reads (`props_bundle::handler_member`): a member whose
/// type ends in one of these two names is an event a component owns, so a value written there is the
/// closure a view would write. The two macros live in different crates and cannot share the helper,
/// so the ten lines are written twice on purpose — the rule, not the code, is what has to agree.
fn handler_event(ty: &Type) -> Option<(Type, bool)> {
    fn named(ty: &Type) -> Option<(String, Type)> {
        let Type::Path(p) = ty else { return None };
        let seg = p.path.segments.last()?;
        if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
            if let Some(syn::GenericArgument::Type(event)) = args.args.first() {
                return Some((seg.ident.to_string(), event.clone()));
            }
        }
        None
    }
    let stripped = strip_outer_option(ty).unwrap_or_else(|| ty.clone());
    let (name, event) = named(&stripped)?;
    match name.as_str() {
        "Handler" => Some((event, false)),
        "Callback" => Some((event, true)),
        _ => None,
    }
}

fn strip_outer_option(ty: &Type) -> Option<Type> {
    if let Type::Path(p) = ty {
        let seg = p.path.segments.last()?;
        if seg.ident == "Option" {
            if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                if let Some(syn::GenericArgument::Type(inner)) = args.args.first() {
                    return Some(inner.clone());
                }
            }
        }
    }
    None
}

fn is_number_type(ty: &Type) -> bool {
    let Type::Path(path) = ty else {
        return false;
    };
    let Some(segment) = path.path.segments.last() else {
        return false;
    };
    matches!(
        segment.ident.to_string().as_str(),
        "u8" | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "f32"
            | "f64"
    ) && matches!(segment.arguments, syn::PathArguments::None)
}

fn type_has_elided_lifetime(ty: &Type) -> bool {
    match ty {
        Type::Reference(r) => r.lifetime.is_none() || type_has_elided_lifetime(&r.elem),
        Type::Path(p) => p.path.segments.iter().any(|seg| {
            if let syn::PathArguments::AngleBracketed(args) = &seg.arguments {
                args.args.iter().any(|arg| match arg {
                    syn::GenericArgument::Type(inner) => type_has_elided_lifetime(inner),
                    syn::GenericArgument::Lifetime(lt) => lt.ident == "_",
                    _ => false,
                })
            } else {
                false
            }
        }),
        Type::Slice(s) => type_has_elided_lifetime(&s.elem),
        Type::Tuple(t) => t.elems.iter().any(type_has_elided_lifetime),
        _ => false,
    }
}

fn add_lifetime_to_type(ty: &mut Type, lt: &syn::Lifetime) {
    match ty {
        Type::Reference(r) => {
            if r.lifetime.is_none() {
                r.lifetime = Some(lt.clone());
            }
            add_lifetime_to_type(&mut r.elem, lt);
        }
        Type::Path(p) => {
            for seg in &mut p.path.segments {
                if let syn::PathArguments::AngleBracketed(args) = &mut seg.arguments {
                    for arg in &mut args.args {
                        if let syn::GenericArgument::Type(inner) = arg {
                            add_lifetime_to_type(inner, lt);
                        }
                    }
                }
            }
        }
        Type::Slice(s) => add_lifetime_to_type(&mut s.elem, lt),
        Type::Tuple(t) => {
            for elem in &mut t.elems {
                add_lifetime_to_type(elem, lt);
            }
        }
        _ => {}
    }
}

/// The `props` argument carrying a positional passthrough bundle, if the
/// component declares one: an argument literally named `props` whose type is
/// a `*PositionProps` bundle.
fn passthrough_field(fields: &[Field]) -> Option<syn::Ident> {
    fields
        .iter()
        .find(|f| {
            f.name == "props"
                && matches!(
                    &f.ty,
                    Type::Path(p)
                        if p.path
                            .segments
                            .last()
                            .is_some_and(|seg| seg.ident.to_string().ends_with("PositionProps"))
                )
        })
        .map(|f| f.name.clone())
}

/// The positional setter table: when the component takes a passthrough
/// bundle, these names forward onto the bundle instead of the surface, so
/// the box the component builds receives them at the spread site.
/// The props struct's field lines: every argument keeps its name and type.
fn builder_field_lines(fields: &[Field]) -> Vec<TokenStream2> {
    fields
        .iter()
        .map(|f| {
            let (n, t) = (&f.name, &f.ty);
            quote! { pub #n: #t }
        })
        .collect()
}

/// The builder's stored field lines: the passthrough bundle is held
/// directly; every other argument is optional plus its condition list.
fn builder_stored_lines(fields: &[Field], held: &[syn::Ident]) -> Vec<TokenStream2> {
    fields
        .iter()
        .map(|f| {
            let (n, t) = (&f.name, &f.ty);
            if held.contains(&f.name) {
                return quote! { #n: #t };
            }
            if f.is_children {
                return quote! { #n: ::std::option::Option<#t> };
            }
            let when = format_ident!("__when_{}", n);
            let stored_ty = if f.optional {
                let value_ty = strip_outer_option(t).unwrap();
                quote! { ::std::option::Option<#value_ty> }
            } else {
                quote! { #t }
            };
            quote! {
                #n: ::std::option::Option<#t>,
                #when: ::std::vec::Vec<(::std::boxed::Box<dyn Fn() -> bool>, #stored_ty)>
            }
        })
        .collect()
}

/// The builder constructor's initializer lines, matching the stored fields.
fn builder_init_lines(fields: &[Field], held: &[syn::Ident]) -> Vec<TokenStream2> {
    fields
        .iter()
        .map(|f| {
            let (n, t) = (&f.name, &f.ty);
            if held.contains(&f.name) {
                return quote! { #n: #t ::new() };
            }
            if f.is_children {
                return quote! { #n: ::std::option::Option::None };
            }
            let when = format_ident!("__when_{}", n);
            quote! {
                #n: ::std::option::Option::None,
                #when: ::std::vec::Vec::new()
            }
        })
        .collect()
}

/// The arguments the builder holds directly instead of behind `Option`:
/// the positional passthrough bundle and the paint-marker bundle.
fn direct_held(
    passthrough: Option<&syn::Ident>,
    expand_bundle: Option<&syn::Ident>,
) -> Vec<syn::Ident> {
    let mut held: Vec<syn::Ident> = Vec::new();
    if let Some(pt) = passthrough {
        held.push(pt.clone());
    }
    if let Some(bundle) = expand_bundle {
        held.push(bundle.clone());
    }
    held
}

/// The `ComponentArg` entries a component publishes as `MANIFEST`.
///
/// Every entry is `stringify!` of what the author wrote — the name, the type as declared, the default
/// expression, the grammar's module path — so the manifest is a rendering of the signature and cannot
/// drift from it. Nothing here interprets a type: `Option<T>`, an enum, a bundle and a scalar all read
/// as their own text, and the tool that consumes the list decides what they mean.
fn manifest_lines(fields: &[Field], runtime: &TokenStream2) -> Vec<TokenStream2> {
    fields
        .iter()
        .map(|f| {
            // The name is what a *panel* lists and an author types: an attribute, so kebab. The type,
            // the default and the grammar beside it are the source's own text, because those are
            // read by whoever writes the declaration.
            let name = riode_grammar::spelling::kebab(&f.name.to_string());
            let ty = token_text(&f.ty.to_token_stream());
            let default = match &f.default {
                Some(expr) => {
                    let text = token_text(expr);
                    quote! { ::core::option::Option::Some(#text) }
                }
                None => quote! { ::core::option::Option::None },
            };
            let children = f.is_children;
            let expand = f.expand;
            let grammar = match &f.grammar {
                Some(path) => {
                    let text = token_text(&path.to_token_stream());
                    quote! { ::core::option::Option::Some(#text) }
                }
                None => quote! { ::core::option::Option::None },
            };
            quote! {
                #runtime::__contract::ComponentArg {
                    name: #name,
                    ty: #ty,
                    default: #default,
                    children: #children,
                    expand: #expand,
                    grammar: #grammar,
                }
            }
        })
        .collect()
}

/// Tokens as one readable line.
///
/// `TokenStream::to_string` puts a space between *every* pair, so `Option<String>` renders as
/// `Option < String >` — whitespace between tokens is not information, and a manifest is read by a
/// panel, so the two tokens that would glue into a different token are the only pair that keeps a
/// space (`Option Option` stays two words, `::std` and `<String>` do not become `::std` glued to a
/// punct with a space in it).
fn token_text(tokens: &TokenStream2) -> String {
    let mut out = String::new();
    for token in tokens.clone() {
        let text = token.to_string();
        let glues = match (out.chars().last(), text.chars().next()) {
            (Some(a), Some(b)) => is_word(a) && is_word(b),
            _ => false,
        };
        if glues {
            out.push(' ');
        }
        out.push_str(&text);
    }
    out
}

/// Whether a character can be part of an identifier or a number — the pair that must not touch.
fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The capitalized name stem the generated props types build on.
fn type_stem_of(name: &syn::Ident) -> String {
    let s = name.to_string();
    let mut c = s.chars();
    match c.next() {
        Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
        None => s,
    }
}

/// The props type a component's name generates — `Mixer` owns `MixerProps`.
///
/// The wrapper names it to publish `MANIFEST` at the boundary it creates, so the name is the
/// contract between the two halves of one expansion; it lives here, beside the type it names.
pub(crate) fn props_type(name: &syn::Ident) -> syn::Ident {
    format_ident!("{}Props", type_stem_of(name))
}

/// The axes support an axes-declaring component's builder carries: the
/// initialized `AxisBits` field and the one door the call site's minted handle
/// comes through.
fn axes_support(
    runtime: &TokenStream2,
    group: Option<(&syn::Ident, &Type)>,
) -> (TokenStream2, Vec<TokenStream2>) {
    let Some((_, ty)) = group else {
        return (
            quote! { #runtime::dsl::axis::AxisBits::default() },
            Vec::new(),
        );
    };
    let init = quote! { #runtime::dsl::axis::AxisBits::from_specs(
        <#ty as #runtime::dsl::HasAxes>::AXES,
    ) };
    // The call site mints one mask per instance (`@name=` writes it, `if @name` reads it); this is
    // the one door it reaches the component through, and the body then splats the group.
    let methods = vec![quote! {
        pub fn axes(mut self, handle: #runtime::dsl::axis::Axes) -> Self {
            self.axes.handle = handle;
            self
        }
    }];
    (init, methods)
}

/// The component's generics, with a synthesized lifetime added when any
/// argument's type carried an elided one.
fn lifted_generics(input: &ItemFn, fields: &mut [Field]) -> syn::Generics {
    let mut generics = input.sig.generics.clone();
    if synthesize_lifetime(fields) {
        let lt_param: syn::GenericParam = syn::parse_quote!('__riode_a);
        generics.params.insert(0, lt_param);
    }
    generics
}

/// The held-directly bundles are not `Option`-unwrapped: build() passes them
/// through as they stand.
fn finalize_takes(takes: &mut Vec<TokenStream2>, held: &[syn::Ident]) {
    for h in held {
        takes.push(quote! { #h: self.#h });
    }
}

/// The generated build()'s component call: an axes-declaring component takes
/// its mask handle as the trailing argument.
fn component_call(
    name: &syn::Ident,
    arg_names: &[TokenStream2],
    group: Option<(&syn::Ident, &Type)>,
    deferred: bool,
) -> TokenStream2 {
    // The implicit names join the list, so a zero-prop component still gets a
    // well-formed call.
    let mut call: Vec<TokenStream2> = arg_names.to_vec();
    if let Some((ident, _)) = group {
        call.push(quote! { #ident });
    }
    // A component that declares `#[context]` is not called here: the builder hands back the
    // deferred element instead, and the body runs where its channels can be read.
    match deferred {
        true => quote! { #name::build(#(#call),*) },
        false => quote! { #name(#(#call),*) },
    }
}

#[cfg(test)]
#[path = "props_tests.rs"]
mod props_tests;

#[cfg(test)]
mod surface_tests {
    use super::*;

    /// The generated surface and the attribute table's classification are one list.
    ///
    /// `#[component]` writes one setter per surface name, so a name the table classifies but the
    /// macro does not know is a setter nobody can write — and a name the macro knows that the table
    /// does not is a surface the vocabulary no longer states. Both directions are the same failure:
    /// two classifications, one of them stale. This is the gate that keeps it to one.
    #[test]
    fn the_generated_surface_is_the_tables_surface() {
        let runtime = quote! { ::riode };
        let mut generated: Vec<String> = geometry_setter_defs(&runtime)
            .into_iter()
            .map(|(name, _, _, _)| name.to_string())
            .collect();
        generated.sort();
        let mut classified: Vec<String> = crate::engine::surface_table::surface_names()
            .map(str::to_string)
            .collect();
        classified.sort();
        assert_eq!(
            generated, classified,
            "the macro generates exactly the table's surface, and nothing else"
        );
    }

    /// The two halves of the surface are disjoint, and every row is reachable.
    ///
    /// A name in both lists would be generated *and* refused — the arm wins, so the setter would
    /// exist and be unreachable, which is the failure mode nobody notices. Reachability is the
    /// second half: a slot the lookup cannot find is a row the match on `SurfaceSlot` never takes.
    #[test]
    fn the_surface_and_the_body_owned_names_are_disjoint() {
        for name in crate::engine::surface_table::surface_names() {
            assert!(
                crate::engine::surface_table::body_owned(name).is_none(),
                "`{name}` is both a surface slot and the body's"
            );
        }
        for (name, slot) in crate::engine::surface_table::SURFACE {
            assert_eq!(
                crate::engine::surface_table::surface_slot(name),
                Some(*slot),
                "`{name}` is a row the lookup does not find"
            );
        }
    }

    /// The body-owned refusals name every name the table gives to the body, and no other.
    #[test]
    fn the_refusals_are_the_tables_body_owned_names() {
        let runtime = quote! { ::riode };
        let refusals = arms_the_body_owns("Panel");
        assert_eq!(
            refusals.len(),
            crate::engine::surface_table::body_owned_names().count(),
            "one refusal per name the body owns"
        );
    }
}
