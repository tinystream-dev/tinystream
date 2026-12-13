// SPDX-License-Identifier: MPL-2.0

//! The macros of the Cobia SDK. Use them through the `cobia_sdk` crate.

use proc_macro::TokenStream;
use syn::{DeriveInput, ItemFn, ItemImpl, parse_macro_input};

mod action;
mod choices;
mod export;
mod manifest;
mod settings;
mod test;
mod words;

/// Makes a struct a form: an extension's settings, or what each person fills in for a notifier.
///
/// Each field is a field on the form, labelled after its name and with its doc comment as help
/// text. Its type says what it is: `String`, `Url`, `bool`, numbers, `Secret<T>` (sealed, written
/// but never shown again), `Map<Library, T>` (a value per library), an enum with
/// `#[derive(Choices)]` (a select), or an `Option` of these, which can be left empty.
///
/// `#[setting(…)]` tunes a field:
///
/// - `default = "https://ntfy.sh"`: the value used while nothing is saved.
/// - `label = "Server"` and `help = "…"`: instead of the ones made from its name and doc comment.
/// - `options = path::to::function`: makes it a select whose options come from the extension. The
///   function is `async` and gives `Vec` of choices, like `(value, label)` pairs, or a `Result` of
///   one. It's also asked while the extension isn't running, when `Extension::running` is `None`;
///   without any choices, the field is a text field instead.
/// - `min = 1`, `max = 10`: bounds for a number.
#[proc_macro_derive(Settings, attributes(setting))]
pub fn derive_settings(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    settings::derive(input).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Makes an enum what a view's buttons do, for
/// [`UserSettings`](https://docs.rs/cobia-sdk/latest/cobia_sdk/trait.UserSettings.html).
///
/// Variants can hold values, like `Remove(i64)` or `Rename { id: i64, name: String }`, which are
/// written as JSON in the view and read back when the button is pressed.
#[proc_macro_derive(Action)]
pub fn derive_action(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    action::derive(input).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Makes an enum whose variants hold nothing the options of a select, for a settings field.
///
/// Each variant's value is its name in `kebab-case`, and its label its name in words.
/// `#[choice(label = "…", value = "…")]` gives others.
#[proc_macro_derive(Choices, attributes(choice))]
pub fn derive_choices(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    choices::derive(input).unwrap_or_else(syn::Error::into_compile_error).into()
}

#[proc_macro_attribute]
pub fn export(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        let args = proc_macro2::TokenStream::from(args);
        return syn::Error::new_spanned(args, "#[export] takes nothing").into_compile_error().into();
    }
    let item = parse_macro_input!(input as ItemImpl);
    export::export(item).unwrap_or_else(syn::Error::into_compile_error).into()
}

/// Runs an `async fn` as a test, against the [`TestHost`] it makes, with virtual time.
///
/// [`TestHost`]: https://docs.rs/cobia-sdk/latest/cobia_sdk/testing/struct.TestHost.html
#[proc_macro_attribute]
pub fn test(args: TokenStream, input: TokenStream) -> TokenStream {
    if !args.is_empty() {
        let args = proc_macro2::TokenStream::from(args);
        return syn::Error::new_spanned(args, "#[cobia_sdk::test] takes nothing").into_compile_error().into();
    }
    let item = parse_macro_input!(input as ItemFn);
    test::test(item).unwrap_or_else(syn::Error::into_compile_error).into()
}
