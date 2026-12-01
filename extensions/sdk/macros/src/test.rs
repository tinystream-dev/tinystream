// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::quote;
use syn::{Error, ItemFn, Result};

pub fn test(mut item: ItemFn) -> Result<TokenStream> {
    if item.sig.asyncness.take().is_none() {
        return Err(Error::new(item.sig.fn_token.span, "#[tinystream::test] goes on an `async fn`"));
    }
    let body = &item.block;
    let attrs = &item.attrs;
    let vis = &item.vis;
    let sig = &item.sig;

    Ok(quote! {
        #[::core::prelude::v1::test]
        #(#attrs)*
        #vis #sig {
            ::tinystream::testing::run(async move #body)
        }
    })
}
