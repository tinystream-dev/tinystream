// SPDX-License-Identifier: MPL-2.0

//! What the macros expand to. Not part of the SDK's API.

use std::marker::PhantomData;
use std::pin::Pin;
use std::time::Duration;

pub use serde_json::{self, Map as Object, Value};

use crate::Result;
use crate::events::{Event, Events};
use crate::form::{Choice, Each, Field, Kind, Range};
use crate::settings::{Choices, Setting};
use crate::timers::Timers;
use crate::websocket::{Socket, Sockets};

/// What `#[export]` on `impl Extension` gives a type.
#[diagnostic::on_unimplemented(
    message = "`{Self}` isn't exported",
    label = "add `#[export]` to its `impl Extension`",
    note = "`#[export]` embeds the manifest from `Cargo.toml` and plugs the extension into cobia"
)]
pub trait Exported {
    /// The manifest, as JSON.
    const MANIFEST: &'static str;

    /// How a [`TestHost`](crate::testing::TestHost) calls the registries it plugs into.
    fn handlers() -> Handlers<Self>
    where
        Self: Sized;
}

#[diagnostic::on_unimplemented(
    message = "`{Self}`'s timers aren't exported",
    label = "add `#[export]` to its `impl Timers`"
)]
pub trait ExportedTimers {}

#[diagnostic::on_unimplemented(
    message = "`{Self}`'s events aren't exported",
    label = "add `#[export]` to its `impl Events`"
)]
pub trait ExportedEvents {
    /// The kinds of events it hears about: those it wrote a method for.
    const EVENTS: &'static [Subscription];

    /// Hands `events` to the methods for them, all at once to batched ones.
    fn handle(&self, events: Vec<Event>) -> impl Future<Output = Result<()>>;
}

/// A kind of event an extension hears about, as in its manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subscription {
    pub kind: &'static str,
    pub batch: Option<Window>,
}

/// How events of a kind wait to come together: those with the same value in the field `by`, until
/// none came for `quiet`, or the first has waited `at_most`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    pub by: &'static str,
    pub quiet: Duration,
    pub at_most: Duration,
}

#[diagnostic::on_unimplemented(
    message = "`{Self}`'s notifier isn't exported",
    label = "add `#[export]` to its `impl Notifier`"
)]
pub trait ExportedNotifier {}

#[diagnostic::on_unimplemented(
    message = "`{Self}`'s section in people's settings isn't exported",
    label = "add `#[export]` to its `impl UserSettings`"
)]
pub trait ExportedUserSettings {}

#[diagnostic::on_unimplemented(
    message = "`{Self}`'s sockets aren't exported",
    label = "add `#[export]` to its `impl Sockets`"
)]
pub trait ExportedSockets {}

pub type Boxed<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// The registries an extension plugs into, for calls a [`TestHost`](crate::testing::TestHost)
/// makes by itself, as time passes.
pub struct Handlers<T> {
    pub fired: Option<for<'a> fn(&'a T, &'a str) -> Boxed<'a, Result<()>>>,
    pub closed: Option<Closed<T>>,
    pub handle: Option<Handle<T>>,
    pub events: &'static [Subscription],
}

pub type Handle<T> = for<'a> fn(&'a T, Vec<Event>) -> Boxed<'a, Result<()>>;

pub type Closed<T> = for<'a> fn(&'a T, Socket, u16, &'a str) -> Boxed<'a, Result<()>>;

/// Finds which registries a type plugs into, for [`Handlers`]: `(&&Probe::<T>::new()).fired()`
/// picks the impl for `&Probe<T>` when `T` implements the registry's trait, and the one for
/// `Probe<T>` when it doesn't.
pub struct Probe<T>(PhantomData<T>);

impl<T> Probe<T> {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self(PhantomData)
    }
}

pub mod probe {
    use super::*;

    fn fired<'a, T: Timers>(extension: &'a T, name: &'a str) -> Boxed<'a, Result<()>> {
        Box::pin(extension.fired(name))
    }

    pub trait ViaTimers<T> {
        fn fired(&self) -> Option<for<'a> fn(&'a T, &'a str) -> Boxed<'a, Result<()>>>;
    }

    impl<T: Timers> ViaTimers<T> for &Probe<T> {
        fn fired(&self) -> Option<for<'a> fn(&'a T, &'a str) -> Boxed<'a, Result<()>>> {
            Some(fired::<T>)
        }
    }

    pub trait NoTimers<T> {
        fn fired(&self) -> Option<for<'a> fn(&'a T, &'a str) -> Boxed<'a, Result<()>>>;
    }

    impl<T> NoTimers<T> for Probe<T> {
        fn fired(&self) -> Option<for<'a> fn(&'a T, &'a str) -> Boxed<'a, Result<()>>> {
            None
        }
    }

    fn handle<T: Events>(extension: &T, events: Vec<Event>) -> Boxed<'_, Result<()>> {
        Box::pin(extension.handle(events))
    }

    pub trait ViaEvents<T> {
        fn handle(&self) -> Option<Handle<T>>;
        fn events(&self) -> &'static [Subscription];
    }

    impl<T: Events> ViaEvents<T> for &Probe<T> {
        fn handle(&self) -> Option<Handle<T>> {
            Some(handle::<T>)
        }

        fn events(&self) -> &'static [Subscription] {
            T::EVENTS
        }
    }

    pub trait NoEvents<T> {
        fn handle(&self) -> Option<Handle<T>>;
        fn events(&self) -> &'static [Subscription];
    }

    impl<T> NoEvents<T> for Probe<T> {
        fn handle(&self) -> Option<Handle<T>> {
            None
        }

        fn events(&self) -> &'static [Subscription] {
            &[]
        }
    }

    fn closed<'a, T: Sockets>(extension: &'a T, socket: Socket, code: u16, reason: &'a str) -> Boxed<'a, Result<()>> {
        Box::pin(extension.closed(socket, code, reason))
    }

    pub trait ViaSockets<T> {
        fn closed(&self) -> Option<Closed<T>>;
    }

    impl<T: Sockets> ViaSockets<T> for &Probe<T> {
        fn closed(&self) -> Option<Closed<T>> {
            Some(closed::<T>)
        }
    }

    pub trait NoSockets<T> {
        fn closed(&self) -> Option<Closed<T>>;
    }

    impl<T> NoSockets<T> for Probe<T> {
        fn closed(&self) -> Option<Closed<T>> {
            None
        }
    }
}

/// Reads a field of a settings struct from its form's values.
pub fn field<T: Setting>(
    values: &Object<String, Value>,
    name: &str,
    label: &str,
    default: Option<Value>,
) -> Result<T, String> {
    let value = values.get(name).filter(|v| !v.is_null()).or(default.as_ref());
    T::parse(value).map_err(|e| format!("{label} {e}"))
}

/// Describes a field of a settings struct, of type `T` unless `kind` says otherwise.
pub fn describe<T: Setting>(
    name: &str,
    label: &str,
    help: Option<&str>,
    default: Option<Value>,
    kind: Option<Kind>,
) -> Field {
    Field {
        name: name.into(),
        label: label.into(),
        help: help.map(Into::into),
        kind: kind.unwrap_or_else(T::kind),
        required: T::required() && default.is_none(),
        default,
    }
}

/// A field of type `T` whose options come from the extension. Without any, like while the
/// extension can't list them, it's a text field, so its value can still be entered and kept.
pub fn options<T: Setting, C: Into<Choice>>(choices: impl IntoIterator<Item = C>) -> Kind {
    let choices: Vec<Choice> = choices.into_iter().map(Into::into).collect();
    match (T::kind(), choices.is_empty()) {
        (Kind::LibraryMap(_), true) => Kind::LibraryMap(Each::Text),
        (Kind::LibraryMap(_), false) => Kind::LibraryMap(Each::Select(choices)),
        (_, true) => Kind::Text,
        (_, false) => Kind::Select(choices),
    }
}

/// What a `#[setting(options = …)]` function can give: choices, or a `Result` of them.
pub trait IntoChoices {
    fn into_choices(self) -> Vec<Choice>;
}

impl<C: Into<Choice>> IntoChoices for Vec<C> {
    fn into_choices(self) -> Vec<Choice> {
        self.into_iter().map(Into::into).collect()
    }
}

impl<C: Into<Choice>, E: std::fmt::Display> IntoChoices for Result<Vec<C>, E> {
    fn into_choices(self) -> Vec<Choice> {
        match self {
            Ok(choices) => choices.into_choices(),
            Err(e) => {
                crate::log::write(crate::log::Level::Warn, format_args!("couldn't list a setting's options: {e}"));
                Vec::new()
            },
        }
    }
}

/// Narrows a number field to `min` and `max`.
pub fn ranged(kind: Kind, min: Option<f64>, max: Option<f64>) -> Kind {
    let narrow = |range: Range| Range {
        min: match (range.min, min) {
            (Some(a), Some(b)) if b.is_finite() => Some(a.max(b)),
            (_, Some(b)) => Some(b),
            (a, None) => a,
        },
        max: match (range.max, max) {
            (Some(a), Some(b)) if b.is_finite() => Some(a.min(b)),
            (_, Some(b)) => Some(b),
            (a, None) => a,
        },
        ..range
    };
    match kind {
        Kind::Number(range) => Kind::Number(narrow(range)),
        Kind::LibraryMap(Each::Number(range)) => Kind::LibraryMap(Each::Number(narrow(range))),
        other => other,
    }
}

pub fn choices_kind<T: Choices>() -> Kind {
    Kind::Select(T::choices())
}

pub fn choices_each<T: Choices>() -> Each {
    Each::Select(T::choices())
}

pub fn choices_parse<T: Choices>(value: Option<&Value>) -> Result<T, String> {
    match value {
        Some(Value::String(s)) => T::from_value(s).ok_or_else(|| "should be one of its choices".into()),
        Some(_) => Err("should be one of its choices".into()),
        None => Err("is needed".into()),
    }
}

pub fn choices_value<T: Choices>(value: &T) -> Option<Value> {
    Some(Value::String(value.value().into()))
}

/// Reads the values an action holds, written after its name and a colon.
pub fn action_values<T: serde::de::DeserializeOwned>(json: &str) -> Option<T> {
    serde_json::from_str(json).ok()
}

/// Writes the values an action holds after its name and a colon.
pub fn action_with<T: serde::Serialize>(name: &str, values: &T) -> String {
    format!("{name}:{}", serde_json::to_string(values).expect("actions' values write as JSON"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranged_narrows_without_widening() {
        let u8_kind = Kind::Number(Range { min: Some(0.0), max: Some(255.0), integer: true });
        assert_eq!(
            ranged(u8_kind.clone(), Some(-10.0), Some(300.0)),
            Kind::Number(Range { min: Some(0.0), max: Some(255.0), integer: true })
        );
        assert_eq!(
            ranged(u8_kind.clone(), Some(5.0), Some(100.0)),
            Kind::Number(Range { min: Some(5.0), max: Some(100.0), integer: true })
        );
        assert_eq!(
            ranged(u8_kind, Some(-5.0), Some(100.0)),
            Kind::Number(Range { min: Some(0.0), max: Some(100.0), integer: true })
        );

        let invalid = ranged(
            Kind::Number(Range { min: Some(0.0), max: Some(255.0), integer: true }),
            Some(f64::NAN),
            Some(f64::INFINITY),
        );
        let Kind::Number(invalid) = invalid else { panic!("expected a number range") };
        assert!(invalid.min.unwrap().is_nan());
        assert_eq!(invalid.max, Some(f64::INFINITY));

        let open = Kind::Number(Range { min: None, max: None, integer: false });
        assert_eq!(
            ranged(open, Some(-1.5), Some(2.5)),
            Kind::Number(Range { min: Some(-1.5), max: Some(2.5), integer: false })
        );

        let per_library = Kind::LibraryMap(Each::Number(Range { min: Some(0.0), max: Some(10.0), integer: true }));
        assert_eq!(
            ranged(per_library, Some(-5.0), Some(20.0)),
            Kind::LibraryMap(Each::Number(Range { min: Some(0.0), max: Some(10.0), integer: true }))
        );
    }
}
