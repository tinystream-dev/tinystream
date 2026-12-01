// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, ImplItem, ItemImpl, Result, Type};

use crate::manifest;

const TRAITS: &str = "Extension, Notifier, Timers or Sockets";

pub fn export(item: ItemImpl) -> Result<TokenStream> {
    let Some((path, _)) = &item.trait_ else {
        return Err(Error::new(item.self_ty.span(), format!("#[export] goes on an impl of {TRAITS}")));
    };
    if !item.generics.params.is_empty() {
        return Err(Error::new(item.generics.span(), "exported types can't be generic"));
    }
    let name = path.segments.last().map(|s| s.ident.to_string()).unwrap_or_default();

    match name.as_str() {
        "Extension" => extension(item),
        "Notifier" => registry(item, "ExportedNotifier", "notifier", "NotifierExport"),
        "Timers" => registry(item, "ExportedTimers", "timer_handler", "TimerHandler"),
        "Sockets" => registry(item, "ExportedSockets", "websocket_handler", "WebsocketHandler"),
        _ => Err(Error::new(path.span(), format!("#[export] goes on an impl of {TRAITS}"))),
    }
}

/// Exports `world`'s interface, implemented by the SDK's `adapter` for the extension's type.
fn world(ty: &Type, world: &str, adapter: &str) -> TokenStream {
    let module = format_ident!("{world}");
    let export = format_ident!("export_{world}");
    let adapter = format_ident!("{adapter}");
    let alias = format_ident!("__{adapter}");
    quote! {
        #[cfg(target_arch = "wasm32")]
        const _: () = {
            type #alias = ::tinystream::sys::exports::#adapter<#ty>;
            ::tinystream::sys::bindings::#module::#export!(#alias with_types_in ::tinystream::sys::bindings::#module);
        };
    }
}

/// Whether the impl says `type Settings = ();`.
fn without_settings(item: &ItemImpl) -> bool {
    item.items.iter().any(|i| match i {
        ImplItem::Type(t) => t.ident == "Settings" && matches!(&t.ty, Type::Tuple(tuple) if tuple.elems.is_empty()),
        _ => false,
    })
}

fn extension(item: ItemImpl) -> Result<TokenStream> {
    let ty = &item.self_ty;
    let json = manifest::read()?;
    let cargo = manifest::path()?.display().to_string();
    let section = manifest::section(&json);
    let lifecycle = world(ty, "lifecycle", "Lifecycle");
    let settings = if without_settings(&item) { quote!() } else { world(ty, "settings", "SettingsPage") };

    Ok(quote! {
        #item

        impl ::tinystream::__private::Exported for #ty {
            const MANIFEST: &'static str = #json;

            fn handlers() -> ::tinystream::__private::Handlers<Self> {
                #[allow(unused_imports)]
                use ::tinystream::__private::probe::*;
                let probe = ::tinystream::__private::Probe::<Self>::new();
                ::tinystream::__private::Handlers { fired: (&&probe).fired(), closed: (&&probe).closed() }
            }
        }

        const _: &[u8] = ::std::include_bytes!(#cargo);
        #section
        #lifecycle
        #settings
    })
}

/// Exports a registry the extension plugs into by implementing its trait.
fn registry(item: ItemImpl, marker: &str, module: &str, adapter: &str) -> Result<TokenStream> {
    let ty = &item.self_ty;
    let marker = format_ident!("{marker}");
    let world = world(ty, module, adapter);

    Ok(quote! {
        #item

        impl ::tinystream::__private::#marker for #ty {}
        #world
    })
}
