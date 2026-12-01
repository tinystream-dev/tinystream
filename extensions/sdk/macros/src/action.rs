// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Error, Fields, Result};

use crate::words;

pub fn derive(input: DeriveInput) -> Result<TokenStream> {
    let name = &input.ident;
    let Data::Enum(data) = &input.data else {
        return Err(Error::new(name.span(), "actions are an enum"));
    };
    if !input.generics.params.is_empty() {
        return Err(Error::new(name.span(), "actions can't be generic"));
    }

    let mut encode = Vec::new();
    let mut decode = Vec::new();

    for variant in &data.variants {
        let ident = &variant.ident;
        let key = words::kebab(&ident.to_string());
        let types: Vec<_> = variant.fields.iter().map(|f| &f.ty).collect();
        let bindings: Vec<_> = (0..types.len()).map(|i| format_ident!("v{i}")).collect();

        match &variant.fields {
            Fields::Unit => {
                encode.push(quote!(Self::#ident => ::std::string::String::from(#key)));
                decode.push(quote!((#key, ::std::option::Option::None) => ::std::option::Option::Some(Self::#ident)));
            },
            Fields::Unnamed(_) => {
                encode.push(quote! {
                    Self::#ident(#(#bindings),*) => ::tinystream::__private::action_with(#key, &(#(#bindings,)*))
                });
                decode.push(quote! {
                    (#key, ::std::option::Option::Some(values)) => {
                        let (#(#bindings,)*): (#(#types,)*) = ::tinystream::__private::action_values(values)?;
                        ::std::option::Option::Some(Self::#ident(#(#bindings),*))
                    }
                });
            },
            Fields::Named(fields) => {
                let names: Vec<_> = fields.named.iter().map(|f| f.ident.as_ref().expect("named")).collect();
                encode.push(quote! {
                    Self::#ident { #(#names: #bindings),* } => ::tinystream::__private::action_with(#key, &(#(#bindings,)*))
                });
                decode.push(quote! {
                    (#key, ::std::option::Option::Some(values)) => {
                        let (#(#bindings,)*): (#(#types,)*) = ::tinystream::__private::action_values(values)?;
                        ::std::option::Option::Some(Self::#ident { #(#names: #bindings),* })
                    }
                });
            },
        }
    }

    Ok(quote! {
        impl ::tinystream::Action for #name {
            fn encode(&self) -> ::std::string::String {
                match self { #(#encode),* }
            }

            fn decode(action: &str) -> ::std::option::Option<Self> {
                let (name, values) = match action.split_once(':') {
                    ::std::option::Option::Some((name, values)) => (name, ::std::option::Option::Some(values)),
                    ::std::option::Option::None => (action, ::std::option::Option::None),
                };
                match (name, values) {
                    #(#decode,)*
                    _ => ::std::option::Option::None,
                }
            }
        }
    })
}
