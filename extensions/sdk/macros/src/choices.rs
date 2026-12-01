// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, LitStr, Result};

use crate::words;

pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(name.span(), "choices are an enum whose variants hold nothing"));
    };
    if !input.generics.params.is_empty() || data.variants.is_empty() {
        return Err(Error::new(name.span(), "choices are an enum whose variants hold nothing"));
    }

    let mut choices = Vec::new();
    let mut values = Vec::new();
    let mut parse = Vec::new();

    for variant in &data.variants {
        if !matches!(variant.fields, Fields::Unit) {
            return Err(Error::new(variant.ident.span(), "choices can't hold anything"));
        }
        let ident = &variant.ident;
        let mut value = words::kebab(&ident.to_string());
        let mut label = words::label(&ident.to_string());

        for attr in variant.attrs.iter().filter(|a| a.path().is_ident("choice")) {
            attr.parse_nested_meta(|meta| {
                if meta.path.is_ident("label") {
                    label = meta.value()?.parse::<LitStr>()?.value();
                } else if meta.path.is_ident("value") {
                    value = meta.value()?.parse::<LitStr>()?.value();
                } else {
                    return Err(meta.error("choices take `label` and `value`"));
                }
                Ok(())
            })?;
        }

        choices.push(quote!(::tinystream::form::Choice::new(#value, #label)));
        values.push(quote!(Self::#ident => #value));
        parse.push(quote!(#value => ::std::option::Option::Some(Self::#ident)));
    }

    Ok(quote! {
        impl ::tinystream::Choices for #name {
            fn choices() -> ::std::vec::Vec<::tinystream::form::Choice> {
                ::std::vec![#(#choices),*]
            }

            fn value(&self) -> &'static str {
                match self { #(#values),* }
            }

            fn from_value(value: &str) -> ::std::option::Option<Self> {
                match value {
                    #(#parse,)*
                    _ => ::std::option::Option::None,
                }
            }
        }

        impl ::tinystream::Setting for #name {
            fn kind() -> ::tinystream::form::Kind {
                ::tinystream::__private::choices_kind::<Self>()
            }

            fn parse(
                value: ::std::option::Option<&::tinystream::__private::Value>,
            ) -> ::std::result::Result<Self, ::std::string::String> {
                ::tinystream::__private::choices_parse(value)
            }

            fn to_value(&self) -> ::std::option::Option<::tinystream::__private::Value> {
                ::tinystream::__private::choices_value(self)
            }
        }

        impl ::tinystream::PerLibrary for #name {
            fn each() -> ::tinystream::form::Each {
                ::tinystream::__private::choices_each::<Self>()
            }
        }
    })
}
