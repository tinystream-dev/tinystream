// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, Expr, ImplItem, ItemImpl, Lit, LitStr, Result, Type};
use tinystream_ext_protocol::manifest::{Batch, EventKind, Subscription};

use crate::manifest;

const TRAITS: &str = "Extension, Events, Notifier, UserSettings, Timers or Sockets";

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
        "Events" => events(item),
        "Notifier" => registry(item, "ExportedNotifier", "notifier", "NotifierExport"),
        "UserSettings" => registry(item, "ExportedUserSettings", "user_settings", "UserSettingsExport"),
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
            type #alias = ::tinysdk::sys::exports::#adapter<#ty>;
            ::tinysdk::sys::bindings::#module::#export!(#alias with_types_in ::tinysdk::sys::bindings::#module);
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

        impl ::tinysdk::__private::Exported for #ty {
            const MANIFEST: &'static str = #json;

            fn handlers() -> ::tinysdk::__private::Handlers<Self> {
                #[allow(unused_imports)]
                use ::tinysdk::__private::probe::*;
                let probe = ::tinysdk::__private::Probe::<Self>::new();
                ::tinysdk::__private::Handlers {
                    fired: (&&probe).fired(),
                    closed: (&&probe).closed(),
                    handle: (&&probe).handle(),
                    events: (&&probe).events(),
                }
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

        impl ::tinysdk::__private::#marker for #ty {}
        #world
    })
}

fn batch(attr: &syn::Attribute, kind: EventKind) -> Result<Batch> {
    let (mut by, mut quiet, mut at_most) = (None, None, None);
    attr.parse_nested_meta(|meta| {
        if meta.path.is_ident("by") {
            let value: Expr = meta.value()?.parse()?;
            let field = match &value {
                Expr::Path(p) if p.path.get_ident().is_some() => p.path.get_ident().unwrap().to_string(),
                Expr::Lit(l) if matches!(&l.lit, Lit::Str(_)) => match &l.lit {
                    Lit::Str(s) => s.value(),
                    _ => unreachable!(),
                },
                _ => return Err(Error::new(value.span(), "`by` names a field, like `by = item`")),
            };
            by = Some(kind.field(&field).map_err(|e| Error::new(value.span(), e))?);
        } else if meta.path.is_ident("quiet") {
            quiet = Some(meta.value()?.parse::<LitStr>()?.value());
        } else if meta.path.is_ident("at_most") {
            at_most = Some(meta.value()?.parse::<LitStr>()?.value());
        } else {
            return Err(meta.error("batches take `by`, `quiet` and `at_most`"));
        }
        Ok(())
    })?;

    let missing = || {
        Error::new(
            attr.span(),
            "batches take `by`, `quiet` and `at_most`, like `#[batch(by = item, quiet = \"5m\", at_most = \"30m\")]`",
        )
    };
    let (by, quiet, at_most) = (by.ok_or_else(missing)?, quiet.ok_or_else(missing)?, at_most.ok_or_else(missing)?);
    let batch = Batch { by, quiet, at_most };
    batch.window().map_err(|e| Error::new(attr.span(), e))?;
    Ok(batch)
}

enum Handler {
    Direct(syn::Ident),
    Batched(Box<syn::ImplItemFn>),
}

struct Event {
    subscription: Subscription,
    handler: Handler,
}

fn parse_events(item: &mut ItemImpl) -> Result<Vec<Event>> {
    let mut events = Vec::new();
    for impl_item in std::mem::take(&mut item.items) {
        let ImplItem::Fn(mut method) = impl_item else {
            item.items.push(impl_item);
            continue;
        };
        let name = method.sig.ident.to_string();
        let method_name = |kind: &EventKind| kind.as_str().replace('-', "_");
        let Some(&kind) = EventKind::ALL.iter().find(|k| method_name(k) == name) else {
            let names: Vec<_> = EventKind::ALL.iter().map(method_name).collect();
            return Err(Error::new(
                method.sig.ident.span(),
                format!("there's no event called {name}; events are {}", names.join(", ")),
            ));
        };

        let attrs = std::mem::take(&mut method.attrs);
        let (windows, attrs): (Vec<_>, Vec<_>) = attrs.into_iter().partition(|a| a.path().is_ident("batch"));
        method.attrs = attrs;
        let (handler, batch) = match windows.as_slice() {
            [] => {
                let handler = Handler::Direct(method.sig.ident.clone());
                item.items.push(ImplItem::Fn(method));
                (handler, None)
            },
            [one] => {
                method.sig.ident = format_ident!("__tinystream_batched_{name}");
                method.attrs.push(syn::parse_quote!(#[doc(hidden)]));
                (Handler::Batched(Box::new(method)), Some(batch(one, kind)?))
            },
            [_, second, ..] => return Err(Error::new(second.span(), "an event is batched once")),
        };
        events.push(Event { subscription: Subscription { kind, batch }, handler });
    }
    Ok(events)
}

fn dispatch(events: &[Event]) -> TokenStream {
    let mut collect = Vec::new();
    let mut arms = Vec::new();
    let mut flush = Vec::new();

    for event in events {
        let kind = event.subscription.kind;
        let variant = format_ident!("{}", kind.variant());
        match &event.handler {
            Handler::Batched(method) => {
                let method_name = &method.sig.ident;
                let pile = format_ident!("{}", kind.as_str().replace('-', "_"));
                collect.push(quote!(let mut #pile = ::std::vec::Vec::new();));
                arms.push(quote!(::tinysdk::events::Event::#variant(event) => #pile.push(event),));
                flush.push(quote! {
                    if !#pile.is_empty() {
                        self.#method_name(#pile).await?;
                    }
                });
            },
            Handler::Direct(method_name) => arms.push(quote! {
                ::tinysdk::events::Event::#variant(event) => <Self as ::tinysdk::Events>::#method_name(self, event).await?,
            }),
        }
    }

    quote! {
        #(#collect)*
        for event in events {
            #[allow(unreachable_patterns)]
            match event {
                #(#arms)*
                _ => {},
            }
        }
        #(#flush)*
        ::std::result::Result::Ok(())
    }
}

fn events(mut item: ItemImpl) -> Result<TokenStream> {
    let events = parse_events(&mut item)?;
    let ty = &item.self_ty;
    let inherent = events.iter().filter_map(|event| match &event.handler {
        Handler::Batched(method) => Some(method),
        Handler::Direct(_) => None,
    });
    let subscriptions: Vec<_> = events.iter().map(|event| &event.subscription).collect();
    let json = serde_json::json!({ "events": subscriptions }).to_string();
    let dispatch = dispatch(&events);
    let section = manifest::section(&json);
    let world = world(&ty, "event_hook", "EventHook");

    Ok(quote! {
        #item

        impl #ty {
            #(#inherent)*
        }

        impl ::tinysdk::__private::ExportedEvents for #ty {
            const EVENTS: &'static str = #json;

            async fn handle(
                &self,
                events: ::std::vec::Vec<::tinysdk::events::Event>,
            ) -> ::tinysdk::Result<()> {
                #dispatch
            }
        }

        #section
        #world
    })
}
