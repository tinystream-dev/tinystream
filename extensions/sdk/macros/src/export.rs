// SPDX-License-Identifier: MPL-2.0

use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::spanned::Spanned;
use syn::{Error, Expr, ImplItem, ItemImpl, Lit, LitStr, Result, Type};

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

/// Each event's method, kind, variant, and the fields its batches can be made by.
const EVENTS: [(&str, &str, &str, &[&str]); 6] = [
    ("imported", "imported", "Imported", &["library", "show", "item"]),
    ("scan_started", "scan-started", "ScanStarted", &["library"]),
    ("scan_finished", "scan-finished", "ScanFinished", &["library"]),
    ("request_created", "request-created", "RequestCreated", &["library", "user"]),
    ("request_approved", "request-approved", "RequestApproved", &["library", "user"]),
    ("request_declined", "request-declined", "RequestDeclined", &["library", "user"]),
];

/// The longest a batch can wait, in milliseconds: a day.
const LONGEST_BATCH: u64 = 24 * 3_600_000;

struct Batch {
    by: String,
    quiet: (String, u64),
    at_most: (String, u64),
}

/// A duration written like `500ms`, `30s`, `5m` or `1h`, in milliseconds.
fn millis(text: &str) -> Option<u64> {
    let split = text.find(|c: char| !c.is_ascii_digit())?;
    let n: u64 = text[..split].parse().ok()?;
    match &text[split..] {
        "ms" => Some(n),
        "s" => n.checked_mul(1000),
        "m" => n.checked_mul(60_000),
        "h" => n.checked_mul(3_600_000),
        _ => None,
    }
}

fn batch(attr: &syn::Attribute, fields: &[&str]) -> Result<Batch> {
    let (mut by, mut quiet, mut at_most) = (None, None, None);

    attr.parse_nested_meta(|meta| {
        let duration = |lit: LitStr| -> Result<(String, u64)> {
            let text = lit.value();
            match millis(&text) {
                Some(ms) => Ok((text, ms)),
                None => Err(Error::new(lit.span(), "write durations like \"500ms\", \"30s\", \"5m\" or \"1h\"")),
            }
        };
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
            if !fields.contains(&field.as_str()) {
                return Err(Error::new(
                    value.span(),
                    format!("these events can only be batched by {}", fields.join(", ")),
                ));
            }
            by = Some(field);
        } else if meta.path.is_ident("quiet") {
            quiet = Some(duration(meta.value()?.parse()?)?);
        } else if meta.path.is_ident("at_most") {
            at_most = Some(duration(meta.value()?.parse()?)?);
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
    if at_most.1 == 0 || quiet.1 > at_most.1 || at_most.1 > LONGEST_BATCH {
        return Err(Error::new(attr.span(), "a batch waits at most up to 24h, and is quiet for no longer than that"));
    }
    Ok(Batch { by, quiet, at_most })
}

fn events(mut item: ItemImpl) -> Result<TokenStream> {
    let ty = item.self_ty.clone();
    let mut batched = Vec::new();
    let mut subscriptions = Vec::new();
    let mut manifest = Vec::new();
    let mut kept = Vec::new();

    for impl_item in std::mem::take(&mut item.items) {
        let ImplItem::Fn(mut method) = impl_item else {
            kept.push(impl_item);
            continue;
        };
        let name = method.sig.ident.to_string();
        let Some(&(_, kind, variant, fields)) = EVENTS.iter().find(|(m, ..)| *m == name) else {
            let names: Vec<&str> = EVENTS.iter().map(|(m, ..)| *m).collect();
            return Err(Error::new(
                method.sig.ident.span(),
                format!("there's no event called {name}; events are {}", names.join(", ")),
            ));
        };

        let attrs = std::mem::take(&mut method.attrs);
        let (windows, attrs): (Vec<_>, Vec<_>) = attrs.into_iter().partition(|a| a.path().is_ident("batch"));
        method.attrs = attrs;
        let window = match windows.as_slice() {
            [] => None,
            [one] => Some(batch(one, fields)?),
            [_, second, ..] => return Err(Error::new(second.span(), "an event is batched once")),
        };

        let variant = format_ident!("{variant}");
        match window {
            Some(w) => {
                let (by, quiet, at_most) = (&w.by, w.quiet.1, w.at_most.1);
                subscriptions.push(quote! {
                    ::tinysdk::__private::Subscription {
                        kind: #kind,
                        batch: ::std::option::Option::Some(::tinysdk::__private::Window {
                            by: #by,
                            quiet: ::std::time::Duration::from_millis(#quiet),
                            at_most: ::std::time::Duration::from_millis(#at_most),
                        }),
                    }
                });
                manifest.push(serde_json::json!({
                    "type": kind,
                    "batch": {"by": w.by, "quiet": w.quiet.0, "at_most": w.at_most.0},
                }));
                let renamed = format_ident!("__tinystream_batched_{name}");
                method.sig.ident = renamed.clone();
                method.attrs.push(syn::parse_quote!(#[doc(hidden)]));
                batched.push((variant, renamed, method));
            },
            None => {
                subscriptions.push(quote! {
                    ::tinysdk::__private::Subscription { kind: #kind, batch: ::std::option::Option::None }
                });
                manifest.push(serde_json::json!({ "type": kind }));
                let method_name = &method.sig.ident;
                batched.push((variant.clone(), method_name.clone(), method.clone()));
                kept.push(ImplItem::Fn(method));
            },
        }
    }
    item.items = kept;

    let mut collect = Vec::new();
    let mut arms = Vec::new();
    let mut flush = Vec::new();
    let mut inherent = Vec::new();
    for (variant, method_name, method) in &batched {
        if method_name.to_string().starts_with("__tinystream_batched_") {
            let pile = format_ident!("{}", method_name.to_string().trim_start_matches("__tinystream_batched_"));
            collect.push(quote!(let mut #pile = ::std::vec::Vec::new();));
            arms.push(quote!(::tinysdk::events::Event::#variant(event) => #pile.push(event),));
            flush.push(quote! {
                if !#pile.is_empty() {
                    self.#method_name(#pile).await?;
                }
            });
            inherent.push(method);
        } else {
            arms.push(quote! {
                ::tinysdk::events::Event::#variant(event) => <Self as ::tinysdk::Events>::#method_name(self, event).await?,
            });
        }
    }

    let json = serde_json::json!({ "events": manifest }).to_string();
    let section = manifest::section(&json);
    let world = world(&ty, "event_hook", "EventHook");

    Ok(quote! {
        #item

        impl #ty {
            #(#inherent)*
        }

        impl ::tinysdk::__private::ExportedEvents for #ty {
            const EVENTS: &'static [::tinysdk::__private::Subscription] = &[#(#subscriptions),*];

            async fn handle(
                &self,
                events: ::std::vec::Vec<::tinysdk::events::Event>,
            ) -> ::tinysdk::Result<()> {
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

        #section
        #world
    })
}
