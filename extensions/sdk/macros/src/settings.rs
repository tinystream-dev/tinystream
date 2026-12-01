// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::quote;
use syn::spanned::Spanned;
use syn::{Data, DeriveInput, Error, Expr, Fields, LitStr, Path, Result};

use crate::words;

#[derive(Default)]
struct Options {
    default: Option<Expr>,
    label: Option<String>,
    help: Option<String>,
    options: Option<Path>,
    min: Option<Expr>,
    max: Option<Expr>,
}

fn options(field: &syn::Field) -> Result<Options> {
    let mut out = Options::default();

    for attr in field.attrs.iter().filter(|a| a.path().is_ident("setting")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                out.default = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("label") {
                out.label = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("help") {
                out.help = Some(meta.value()?.parse::<LitStr>()?.value());
            } else if meta.path.is_ident("options") {
                out.options = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("min") {
                out.min = Some(meta.value()?.parse()?);
            } else if meta.path.is_ident("max") {
                out.max = Some(meta.value()?.parse()?);
            } else {
                return Err(meta.error("settings take `default`, `label`, `help`, `options`, `min` and `max`"));
            }
            Ok(())
        })?;
    }

    Ok(out)
}

pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(Error::new(input.generics.span(), "settings structs can't be generic"));
    }
    let Data::Struct(data) = &input.data else {
        return Err(Error::new(input.ident.span(), "settings are a struct with named fields"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(Error::new(input.ident.span(), "settings are a struct with named fields"));
    };

    let mut describe = Vec::new();
    let mut read = Vec::new();
    let mut write = Vec::new();

    for field in &fields.named {
        let ident = field.ident.as_ref().expect("named fields have names");
        let ty = &field.ty;
        let key = ident.to_string();
        let key = key.strip_prefix("r#").unwrap_or(&key).to_string();
        let opts = options(field)?;
        let label = opts.label.clone().unwrap_or_else(|| words::label(&key));
        let help = match opts.help.clone().or_else(|| words::doc(&field.attrs)) {
            Some(help) => quote!(::std::option::Option::Some(#help)),
            None => quote!(::std::option::Option::None),
        };
        let default = match &opts.default {
            Some(value) => quote!(::std::option::Option::Some(::tinystream::__private::Value::from(#value))),
            None => quote!(::std::option::Option::None),
        };

        let mut kind = match &opts.options {
            Some(path) => quote! {
                ::std::option::Option::Some(::tinystream::__private::options::<#ty, _>(
                    ::tinystream::__private::IntoChoices::into_choices(#path().await)
                ))
            },
            None => quote!(::std::option::Option::None),
        };
        if opts.min.is_some() || opts.max.is_some() {
            let bound = |b: &Option<Expr>| match b {
                Some(e) => quote!(::std::option::Option::Some((#e) as f64)),
                None => quote!(::std::option::Option::None),
            };
            let (min, max) = (bound(&opts.min), bound(&opts.max));
            kind = quote! {
                ::std::option::Option::Some(::tinystream::__private::ranged(
                    (#kind).unwrap_or_else(<#ty as ::tinystream::Setting>::kind),
                    #min,
                    #max,
                ))
            };
        }

        describe.push(quote! {
            ::tinystream::__private::describe::<#ty>(#key, #label, #help, #default, #kind)
        });
        read.push(quote! {
            #ident: ::tinystream::__private::field::<#ty>(values, #key, #label, #default)?
        });
        write.push(quote! {
            if let ::std::option::Option::Some(value) = ::tinystream::Setting::to_value(&self.#ident) {
                values.insert(#key.into(), value);
            }
        });
    }

    Ok(quote! {
        impl ::tinystream::Settings for #name {
            async fn fields() -> ::std::vec::Vec<::tinystream::form::Field> {
                ::std::vec![#(#describe),*]
            }

            fn from_values(
                values: &::tinystream::__private::Object<::std::string::String, ::tinystream::__private::Value>,
            ) -> ::std::result::Result<Self, ::std::string::String> {
                ::std::result::Result::Ok(Self { #(#read),* })
            }

            fn to_values(&self) -> ::tinystream::__private::Object<::std::string::String, ::tinystream::__private::Value> {
                let mut values = ::tinystream::__private::Object::new();
                #(#write)*
                values
            }
        }
    })
}
