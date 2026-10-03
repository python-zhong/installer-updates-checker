//! `#[derive(Param)]` support for source parameter metadata.
//!
//! Each source implementation in `instckr-core` declares its parameters as a
//! plain struct and annotates every field with `#[param(...)]`. This derive
//! generates the code that parses a resolved TOML table into that struct, and the
//! `ParamHint` metadata the frontends build parameter forms from.
//!
//! The crate is used through its re-export, `instckr_core::params::Param`; nothing
//! here is meant to be depended on directly.

#![warn(missing_docs)]

use proc_macro::TokenStream;
use quote::quote;
use syn::ext::IdentExt;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Expr, Ident, LitStr, Token, parse_macro_input};

// ── Attribute parsing ──────────────────────────────────────────────────────

/// Parsed `#[param_source("kind")]` container attribute
struct ParamSourceAttr {
    kind: String,
    description: Option<String>,
}

impl syn::parse::Parse for ParamSourceAttr {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let kind = input.parse::<LitStr>()?.value();
        let description = if input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            let ident: Ident = input.parse()?;
            if ident == "description" {
                input.parse::<Token![=]>()?;
                Some(input.parse::<LitStr>()?.value())
            } else {
                return Err(syn::Error::new(ident.span(), "expected `description`"));
            }
        } else {
            None
        };
        Ok(ParamSourceAttr { kind, description })
    }
}

/// Parsed field type: built-in `type = ParamType::*` or custom `parser = function_path`
enum ParamFieldType {
    Typed { param_type: Ident },
    Parser { path: syn::Path },
}

/// One field annotation: `#[param(...)]`
struct ParamFieldAttr {
    toml_key: Option<String>,
    field_type: Option<ParamFieldType>,
    required: bool,
    default: Option<Expr>,
    custom: bool,
    /// Emit a virtual ParamHint even for parser/custom fields.
    hint_name: Option<String>,
    hint_type: Option<Ident>,
    hint_required: bool,
    choices: Option<Vec<String>>,
    description: Option<String>,
    template: bool,
}

impl ParamFieldAttr {
    fn default() -> Self {
        Self {
            toml_key: None,
            field_type: None,
            required: false,
            default: None,
            custom: false,
            hint_name: None,
            hint_type: None,
            hint_required: false,
            choices: None,
            description: None,
            template: false,
        }
    }
}

/// Parse a single `#[param(...)]` attribute tokens (inside the parens)
fn parse_param_meta(tokens: proc_macro2::TokenStream) -> syn::Result<ParamFieldAttr> {
    let parser = |input: &syn::parse::ParseBuffer| -> syn::Result<ParamFieldAttr> {
        let mut result = ParamFieldAttr::default();
        while !input.is_empty() {
            let ident: Ident = input.call(syn::Ident::parse_any)?;
            let ident_str = ident.to_string();

            match ident_str.as_str() {
                "toml" => {
                    input.parse::<Token![=]>()?;
                    result.toml_key = Some(input.parse::<LitStr>()?.value());
                }
                "type" => {
                    input.parse::<Token![=]>()?;
                    let path: syn::Path = input.parse()?;
                    let last = path
                        .segments
                        .last()
                        .expect("type path must have at least one segment");
                    result.field_type = Some(ParamFieldType::Typed {
                        param_type: last.ident.clone(),
                    });
                }
                "parser" => {
                    input.parse::<Token![=]>()?;
                    result.field_type = Some(ParamFieldType::Parser {
                        path: input.parse()?,
                    });
                }
                "default" => {
                    input.parse::<Token![=]>()?;
                    result.default = Some(input.parse()?);
                }
                "required" => {
                    result.required = true;
                }
                "custom" => {
                    result.custom = true;
                }
                "hint_name" => {
                    input.parse::<Token![=]>()?;
                    result.hint_name = Some(input.parse::<LitStr>()?.value());
                }
                "hint_type" => {
                    input.parse::<Token![=]>()?;
                    let path: syn::Path = input.parse()?;
                    result.hint_type = Some(
                        path.segments
                            .last()
                            .expect("hint type path must have at least one segment")
                            .ident
                            .clone(),
                    );
                }
                "hint_required" => {
                    result.hint_required = true;
                }
                "suggestions" => {
                    // Accept but silently ignore for backward compat (was renamed to choices)
                    let _ = input.parse::<Token![=]>();
                    let content;
                    syn::bracketed!(content in input);
                    while !content.is_empty() {
                        let _ = content.parse::<LitStr>();
                        if !content.is_empty() {
                            let _ = content.parse::<Token![,]>();
                        }
                    }
                }
                "choices" => {
                    input.parse::<Token![=]>()?;
                    let content;
                    syn::bracketed!(content in input);
                    let mut vals = Vec::new();
                    while !content.is_empty() {
                        vals.push(content.parse::<LitStr>()?.value());
                        if !content.is_empty() {
                            let _ = content.parse::<Token![,]>();
                        }
                    }
                    result.choices = Some(vals);
                }
                "template" => {
                    result.template = true;
                }
                _ => {
                    return Err(syn::Error::new(
                        ident.span(),
                        format!("unknown param attribute: {ident_str}"),
                    ));
                }
            }

            // Skip comma separator
            if !input.is_empty() {
                let _ = input.parse::<Token![,]>();
            }
        }
        Ok(result)
    };

    syn::parse::Parser::parse2(parser, tokens)
}

struct FieldInfo {
    field_name: Ident,
    attr: ParamFieldAttr,
}

fn collect_fields(data: &Data) -> syn::Result<Vec<FieldInfo>> {
    let s = match data {
        Data::Struct(s) => s,
        _ => {
            return Err(syn::Error::new(
                proc_macro2::Span::call_site(),
                "Param can only be derived on structs",
            ));
        }
    };
    let named = match &s.fields {
        syn::Fields::Named(n) => &n.named,
        _ => {
            return Err(syn::Error::new(
                s.fields.span(),
                "Param requires named fields",
            ));
        }
    };

    let mut out = Vec::new();
    for f in named.iter() {
        let param_attrs: Vec<_> = f
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("param"))
            .collect();

        let attr = if param_attrs.is_empty() {
            ParamFieldAttr {
                custom: true,
                ..ParamFieldAttr::default()
            }
        } else if param_attrs.len() == 1 {
            parse_param_meta(param_attrs[0].meta.require_list()?.tokens.clone())?
        } else {
            return Err(syn::Error::new(
                param_attrs[1].span(),
                "duplicate #[param] attribute",
            ));
        };

        // Basic validation: non-custom fields must have type or parser
        if !attr.custom && attr.field_type.is_none() {
            return Err(syn::Error::new(
                f.span(),
                "non-custom field must specify type or parser",
            ));
        }

        let description = f
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("doc"))
            .filter_map(|a| {
                if let syn::Meta::NameValue(ref nv) = a.meta
                    && let syn::Expr::Lit(ref lit) = nv.value
                    && let syn::Lit::Str(ref s) = lit.lit
                {
                    return Some(s.value());
                }
                None
            })
            .collect::<Vec<_>>()
            .join("\n");

        out.push(FieldInfo {
            field_name: f
                .ident
                .clone()
                .expect("named field is required — tuple structs are not supported"),
            attr: ParamFieldAttr {
                description: if description.is_empty() {
                    None
                } else {
                    Some(description)
                },
                ..attr
            },
        });
    }

    Ok(out)
}

// ── Code generation ────────────────────────────────────────────────────────

fn gen_field_from_table(field: &FieldInfo, source_kind: &str) -> proc_macro2::TokenStream {
    let name = &field.field_name;
    let attr = &field.attr;

    if attr.custom {
        return quote! { #name: todo!() };
    }

    let toml_key = attr.toml_key.as_deref().expect("toml key required");
    let kind_lit = syn::LitStr::new(source_kind, proc_macro2::Span::call_site());

    match &attr.field_type {
        Some(ParamFieldType::Typed { param_type }) => {
            let type_str = param_type.to_string();
            match type_str.as_str() {
                "String" => {
                    let base = if attr.required {
                        quote! {
                            config.get(#toml_key).and_then(|v| v.as_str()).map(String::from)
                                .ok_or_else(|| {
                                    RuntimeError::SourceError(
                                        SourceKind::Custom(#kind_lit.into()),
                                        format!("missing required field: {}", #toml_key),
                                    )
                                })?
                        }
                    } else if let Some(d) = &attr.default {
                        quote! {
                            config.get(#toml_key).and_then(|v| v.as_str()).map(String::from)
                                .unwrap_or_else(|| #d.to_string())
                        }
                    } else {
                        quote! {
                            config.get(#toml_key).and_then(|v| v.as_str()).map(String::from)
                        }
                    };
                    if let Some(choices) = &attr.choices
                        && !choices.is_empty()
                    {
                        let lits: Vec<_> = choices
                            .iter()
                            .map(|s| syn::LitStr::new(s, proc_macro2::Span::call_site()))
                            .collect();
                        if attr.required {
                            return quote! {
                                #name: {
                                    let _v = #base;
                                    params::check_choices(#toml_key, &_v, &[#(#lits),*])?;
                                    _v
                                },
                            };
                        } else {
                            return quote! {
                                #name: {
                                    let _v = #base;
                                    if let Some(ref __v) = _v {
                                        params::check_choices(#toml_key, __v, &[#(#lits),*])?;
                                    }
                                    _v
                                },
                            };
                        }
                    }
                    quote! { #name: #base, }
                }
                "Bool" => {
                    let default = attr
                        .default
                        .as_ref()
                        .map(|e| quote!(#e))
                        .unwrap_or(quote!(false));
                    quote! {
                        #name: config
                            .get(#toml_key)
                            .and_then(|v| v.as_bool())
                            .unwrap_or(#default),
                    }
                }
                "Json" => {
                    quote! {
                        #name: params::parse_headers_table(config),
                    }
                }
                _ => quote! { compile_error!("unknown ParamType variant") },
            }
        }
        Some(ParamFieldType::Parser { path }) => {
            quote! {
                #name: #path(config)?,
            }
        }
        None => {
            quote! { compile_error!("missing field type") }
        }
    }
}

fn gen_param_hint(field: &FieldInfo) -> Option<proc_macro2::TokenStream> {
    let attr = &field.attr;

    let choices_tokens = match &attr.choices {
        Some(vals) => {
            let lits: Vec<_> = vals
                .iter()
                .map(|s| syn::LitStr::new(s, proc_macro2::Span::call_site()))
                .collect();
            quote!(&[#(#lits),*])
        }
        None => quote!(&[]),
    };
    let description_tokens = match &attr.description {
        Some(s) => {
            let lit = syn::LitStr::new(s, proc_macro2::Span::call_site());
            quote!(#lit)
        }
        None => quote!(""),
    };

    let template = attr.template;

    // Emit virtual hint when hint_name is set (for custom/parser fields).
    if let Some(hint_name) = &attr.hint_name {
        let hint_type = attr
            .hint_type
            .as_ref()
            .map(|t| quote!(params::ParamType::#t))
            .unwrap_or(quote!(params::ParamType::String));
        let hint_required = attr.hint_required;
        return Some(quote! {
            params::ParamHint {
                name: #hint_name,
                param_type: #hint_type,
                required: #hint_required,
                choices: #choices_tokens,
                description: #description_tokens,
                template_key: #template,
            },
        });
    }

    if attr.custom {
        return None;
    }

    let toml_key = attr.toml_key.as_deref()?;
    let param_type = match &attr.field_type {
        Some(ParamFieldType::Typed { param_type }) => param_type,
        _ => return None, // parser-only fields without hint_name don't emit hints
    };
    let required = attr.required;

    Some(quote! {
        params::ParamHint {
            name: #toml_key,
            param_type: params::ParamType::#param_type,
            required: #required,
            choices: #choices_tokens,
            description: #description_tokens,
            template_key: #template,
        },
    })
}

// ── Derive macro ───────────────────────────────────────────────────────────

/// Derive `Param` for a source params struct.
///
/// # Container attribute
/// `#[param_source("github-release")]` — the source kind string.
///
/// # Field attributes
/// - `#[param(toml = "repo", type = ParamType::String, required)]`
/// - `#[param(toml = "version-type", type = ParamType::String)]`
/// - `#[param(toml = "include-prerelease", type = ParamType::Bool, default = false)]`
/// - `#[param(toml = "headers", type = ParamType::Json)]`
/// - `#[param(toml = "arg", parser = "parse_external_command_args(config)")]`
/// - `#[param(custom)]` — skip in `from_table`
#[proc_macro_derive(Param, attributes(param_source, param))]
pub fn derive_param(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let struct_name = &input.ident;

    // Parse `#[param_source("kind")]` and extract description if provided
    let param_source_attr = input
        .attrs
        .iter()
        .find(|a| a.path().is_ident("param_source"))
        .and_then(|a| a.parse_args::<ParamSourceAttr>().ok());

    let source_kind = param_source_attr
        .as_ref()
        .map(|a| a.kind.clone())
        .unwrap_or_else(|| "unknown".to_string());

    let source_description = match param_source_attr.and_then(|a| a.description) {
        Some(desc) => desc,
        None => input
            .attrs
            .iter()
            .filter(|a| a.path().is_ident("doc"))
            .filter_map(|a| {
                if let syn::Meta::NameValue(ref nv) = a.meta
                    && let syn::Expr::Lit(ref lit) = nv.value
                    && let syn::Lit::Str(ref s) = lit.lit
                {
                    Some(s.value())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
    };

    let fields = match collect_fields(&input.data) {
        Ok(f) => f,
        Err(e) => return e.to_compile_error().into(),
    };

    let field_table: Vec<_> = fields
        .iter()
        .map(|f| gen_field_from_table(f, &source_kind))
        .collect();

    let hint_entries: Vec<_> = fields.iter().filter_map(gen_param_hint).collect();

    let expanded = quote! {
        impl ::instckr_core::params::Param for #struct_name {
            fn from_table(config: &::instckr_core::data::TOMLTable) -> Result<Self, ::instckr_core::common::RuntimeError> {
                use ::instckr_core::{common::RuntimeError, params, data::SourceKind};
                Ok(Self {
                    #(#field_table)*
                })
            }

            fn param_hints() -> &'static [::instckr_core::params::ParamHint] {
                use ::instckr_core::params;
                &[
                    #(#hint_entries)*
                ]
            }

            fn source_description() -> &'static str {
                #source_description
            }
        }
    };

    expanded.into()
}
