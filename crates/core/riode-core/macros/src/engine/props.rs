// Single responsibility: `*Props` struct generation, argument binding, and facet-based surface passthrough.

use proc_macro2::TokenStream as TokenStream2;
use quote::{format_ident, quote};
use riode_property_schema::SizeProperty;
use syn::{FnArg, ItemFn, Pat, Type};

struct Field {
    name: syn::Ident,
    ty: Type,
    optional: bool,
    default: Option<TokenStream2>,
    is_children: bool,
}

fn parse_fields(input: &ItemFn) -> syn::Result<Vec<Field>> {
    let mut fields = Vec::new();
    for arg in &input.sig.inputs {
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
        if arg_name == "key" {
            return Err(syn::Error::new_spanned(
                &arg_name,
                "#[component]: `key` is reserved",
            ));
        }

        let mut default = None;
        for attr in &pt.attrs {
            if attr.path().is_ident("prop") {
                attr.parse_nested_meta(|meta| {
                    if meta.path.is_ident("default") {
                        if meta.input.peek(syn::Token![=]) {
                            let value = meta.value()?;
                            let expr: syn::Expr = value.parse()?;
                            default = Some(quote! { #expr });
                        } else {
                            default = Some(quote! { ::std::default::Default::default() });
                        }
                        Ok(())
                    } else {
                        Err(meta.error(
                            "unsupported prop attribute; expected `default` or `default = ...`",
                        ))
                    }
                })?;
            }
        }

        let ty = (*pt.ty).clone();
        let is_children = arg_name == "children";
        let optional = strip_outer_option(&ty).is_some();
        fields.push(Field {
            name: arg_name,
            ty,
            optional,
            default,
            is_children,
        });
    }

    Ok(fields)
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

fn generate_setters(fields: &[Field], runtime: &TokenStream2) -> Vec<TokenStream2> {
    let mut out = Vec::new();
    for f in fields {
        let (n, t) = (&f.name, &f.ty);
        if f.is_children {
            out.push(quote! { pub fn #n(mut self, v: #t) -> Self { self.#n = Some(v); self } });
            continue;
        }
        let setter = if f.optional {
            let inner = strip_outer_option(t).unwrap();
            if is_number_type(&inner) {
                quote! {
                    pub fn #n(mut self, v: impl #runtime::reactive::prop::IntoPropValue<#inner>) -> Self {
                        self.#n = Some(Some(v.into_prop_value().evaluate()));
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
                pub fn #n(mut self, v: impl #runtime::reactive::prop::IntoPropValue<#t>) -> Self {
                    self.#n = Some(v.into_prop_value().evaluate());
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
        let when = format_ident!("__when_{}", n);
        let conditional = if f.optional {
            let inner = strip_outer_option(t).unwrap();
            if is_number_type(&inner) {
                quote! {
                    pub fn #when(
                        mut self,
                        condition: impl Fn() -> bool + 'static,
                        v: impl #runtime::reactive::prop::IntoPropValue<#inner>,
                    ) -> Self {
                        self.#when.push((
                            ::std::boxed::Box::new(condition),
                            Some(v.into_prop_value().evaluate()),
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
                    v: impl #runtime::reactive::prop::IntoPropValue<#t>,
                ) -> Self {
                    self.#when.push((
                        ::std::boxed::Box::new(condition),
                        v.into_prop_value().evaluate(),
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
        };
        out.push(setter);
        out.push(conditional);
    }
    out
}

fn generate_takes(fields: &[Field], name: &syn::Ident) -> Vec<TokenStream2> {
    fields
        .iter()
        .map(|f| {
            let (n, comp) = (&f.name, name.to_string());
            let base = if let Some(default_expr) = &f.default {
                if f.optional {
                    quote! { self.#n.unwrap_or_else(|| ::std::option::Option::Some(#default_expr)) }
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
        })
        .collect()
}

pub(crate) fn expand_props(
    input: &ItemFn,
    runtime: &TokenStream2,
) -> syn::Result<Option<TokenStream2>> {
    let name = &input.sig.ident;
    let type_stem = {
        let s = name.to_string();
        let mut c = s.chars();
        match c.next() {
            Some(f) => format!("{}{}", f.to_uppercase(), c.as_str()),
            None => s,
        }
    };

    let mut fields = parse_fields(input)?;

    let mut generics = input.sig.generics.clone();
    if synthesize_lifetime(&mut fields) {
        let lt_param: syn::GenericParam = syn::parse_quote!('__riode_a);
        generics.params.insert(0, lt_param);
    }

    let public_props = format_ident!("{}Props", type_stem);
    let builder_name = format_ident!("{}PropsBuilder", type_stem);
    let (impl_g, ty_g, where_c) = generics.split_for_impl();

    let struct_fields = fields.iter().map(|f| {
        let (n, t) = (&f.name, &f.ty);
        quote! { pub #n: #t }
    });
    let builder_fields = fields.iter().map(|f| {
        let (n, t) = (&f.name, &f.ty);
        if f.is_children {
            quote! { #n: ::std::option::Option<#t> }
        } else {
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
        }
    });
    let builder_inits = fields.iter().map(|f| {
        let n = &f.name;
        if f.is_children {
            quote! { #n: ::std::option::Option::None }
        } else {
            let when = format_ident!("__when_{}", n);
            quote! {
                #n: ::std::option::Option::None,
                #when: ::std::vec::Vec::new()
            }
        }
    });

    let setters = generate_setters(&fields, runtime);

    let takes = generate_takes(&fields, name);

    let arg_names = fields.iter().map(|f| {
        let n = &f.name;
        quote! { props.#n }
    });

    // Universal surface setters: every `#[component]` props builder carries a
    // `SurfaceProps`, and `SurfaceProps::apply` routes geometry, spacing, and
    // position onto container and leaf nodes alike — no per-tag facet table.
    let skip: Vec<String> = fields.iter().map(|f| f.name.to_string()).collect();
    let surface_setters = surface_setters(&skip, runtime);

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
        }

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
                }
            }
        }

        impl #impl_g #builder_name #ty_g #where_c {
            #(#setters)*
            #(#surface_setters)*

            pub fn key(mut self, k: impl Into<#runtime::foundation::Key>) -> Self {
                self.key = Some(k.into()); self
            }

            pub fn build(self) -> #runtime::internal::Element {
                let props = #public_props { #(#takes,)* key: self.key, surface: self.surface };
                let el = #runtime::dsl::component::IntoElement::into_element(#name(#(#arg_names),*));
                let el = props.surface.apply(el);
                match props.key {
                    Some(__k) => #runtime::internal::Element::with_key(el, __k),
                    None => el,
                }
            }
        }
    }))
}

/// The fixed surface-setter table every component builder shares. `skip`
/// omits names that collide with the component's own typed props.
type SetterDef = (
    &'static str,
    TokenStream2,
    Box<dyn Fn(TokenStream2) -> TokenStream2>,
);

fn geometry_setter_defs(runtime: &TokenStream2) -> Vec<SetterDef> {
    // `Sizing` rather than `Size`, so a surface element takes `w=clamp(280, "fill", 600)` like a
    // group and a leaf do; `Size` and `f32` still convert into it.
    let size = quote! { impl #runtime::reactive::prop::IntoProp<#runtime::prelude::Sizing> };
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
    vec![
        (
            SizeProperty::W.name(),
            size.clone(),
            Box::new(|v| quote! { self.surface.width = Some(#v.into_prop()); self }),
        ),
        (
            SizeProperty::H.name(),
            size.clone(),
            Box::new(|v| quote! { self.surface.height = Some(#v.into_prop()); self }),
        ),
        (
            "m",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_all::prelude::Margin::all(#v.px())); self }),
        ),
        (
            "mx",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_x::prelude::Margin::x(#v.px())); self }),
        ),
        (
            "my",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_y::prelude::Margin::y(#v.px())); self }),
        ),
        (
            "mt",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_top::prelude::Margin::top(#v.px())); self }),
        ),
        (
            "mr",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_right::prelude::Margin::right(#v.px())); self }),
        ),
        (
            "mb",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_bottom::prelude::Margin::bottom(#v.px())); self }),
        ),
        (
            "ml",
            px.clone(),
            Box::new(move |v| quote! { self.surface.merge_margin(#margin_left::prelude::Margin::left(#v.px())); self }),
        ),
        (
            "absolute",
            quote! { impl ::std::convert::Into<bool> },
            Box::new(|v| quote! { self.surface.is_absolute = #v.into(); self }),
        ),
        (
            "x",
            f32_p.clone(),
            Box::new(|v| quote! { self.surface.x = Some(#v.into_prop()); self }),
        ),
        (
            "y",
            f32_p.clone(),
            Box::new(|v| quote! { self.surface.y = Some(#v.into_prop()); self }),
        ),
        (
            "z",
            i32_p.clone(),
            Box::new(|v| quote! { self.surface.z_index = Some(#v.into_prop()); self }),
        ),
        (
            "bind_ref",
            quote! { #runtime::dsl::ElementRef },
            Box::new(|v| quote! { self.surface.bind_ref(#v); self }),
        ),
    ]
}

fn event_setter_defs(runtime: &TokenStream2) -> Vec<SetterDef> {
    let handler = |event: &str| {
        let event = format_ident!("{event}");
        quote! { impl Fn(&#runtime::prelude::#event) + 'static }
    };
    let handled = |event: &str| {
        let event = format_ident!("{event}");
        quote! { impl Fn(&#runtime::prelude::#event) -> #runtime::prelude::Propagation + 'static }
    };
    vec![
        (
            "on_click",
            handler("ClickInfo"),
            Box::new(|v| quote! { self.surface.on_click(#v); self }),
        ),
        (
            "on_pointer_down",
            handler("PointerEvent"),
            Box::new(|v| quote! { self.surface.on_pointer_down(#v); self }),
        ),
        (
            "on_pointer_up",
            handler("PointerEvent"),
            Box::new(|v| quote! { self.surface.on_pointer_up(#v); self }),
        ),
        (
            "on_pointer_move",
            handler("PointerEvent"),
            Box::new(|v| quote! { self.surface.on_pointer_move(#v); self }),
        ),
        (
            "on_pointer_enter",
            handler("HoverInfo"),
            Box::new(|v| quote! { self.surface.on_pointer_enter(#v); self }),
        ),
        (
            "on_pointer_leave",
            handler("HoverInfo"),
            Box::new(|v| quote! { self.surface.on_pointer_leave(#v); self }),
        ),
        (
            "on_drag_start",
            handler("DragInfo"),
            Box::new(|v| quote! { self.surface.on_drag_start(#v); self }),
        ),
        (
            "on_drag_step",
            handler("DragInfo"),
            Box::new(|v| quote! { self.surface.on_drag_step(#v); self }),
        ),
        (
            "on_drag_end",
            handler("DragInfo"),
            Box::new(|v| quote! { self.surface.on_drag_end(#v); self }),
        ),
        (
            "on_wheel",
            handler("WheelInfo"),
            Box::new(|v| quote! { self.surface.on_wheel(#v); self }),
        ),
        (
            "on_key",
            handler("KeyEvent"),
            Box::new(|v| quote! { self.surface.on_key(#v); self }),
        ),
        (
            "on_key_handled",
            handled("KeyEvent"),
            Box::new(|v| quote! { self.surface.on_key_handled(#v); self }),
        ),
    ]
}

fn surface_setters(skip: &[String], runtime: &TokenStream2) -> Vec<TokenStream2> {
    geometry_setter_defs(runtime)
        .into_iter()
        .chain(event_setter_defs(runtime))
        .filter(|(name, _, _)| !skip.iter().any(|s| s == name))
        .map(|(name, ty, apply)| {
            let ident = format_ident!("{}", name);
            let applied = apply(quote! { #ident });
            quote! { pub fn #ident(mut self, #ident: #ty) -> Self { #applied } }
        })
        .collect()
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
