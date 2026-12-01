// SPDX-License-Identifier: MPL-2.0

//! What forms are made of. tinystream draws them on every client with its own components.
//!
//! Settings forms come from [`#[derive(Settings)]`](derive@crate::Settings); these types are for
//! inputs in views, and for looking at forms in tests.

use serde_json::Value;

/// A form field.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// The field's key in the form's values.
    pub name: String,
    pub label: String,
    /// Shown under the field.
    pub help: Option<String>,
    pub kind: Kind,
    /// The value used while nothing is saved.
    pub default: Option<Value>,
    pub required: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Number(Range),
    Toggle,
    Url,
    Select(Vec<Choice>),
    /// Sealed with the server's key, written but never shown again, and only ever handed to the
    /// extension.
    Secret,
    /// A value per library, drawn as a row per library.
    LibraryMap(Each),
}

/// The numbers a number field takes.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Range {
    pub min: Option<f64>,
    pub max: Option<f64>,
    /// Only whole numbers.
    pub integer: bool,
}

/// What each library's value in a [`Kind::LibraryMap`] is.
#[derive(Debug, Clone, PartialEq)]
pub enum Each {
    Text,
    Number(Range),
    Toggle,
    Select(Vec<Choice>),
}

/// One of a select's options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

impl Choice {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self { value: value.into(), label: label.into() }
    }
}

impl From<&str> for Choice {
    fn from(value: &str) -> Self {
        Self::new(value, value)
    }
}

impl From<String> for Choice {
    fn from(value: String) -> Self {
        Self { label: value.clone(), value }
    }
}

impl<V: Into<String>, L: Into<String>> From<(V, L)> for Choice {
    fn from((value, label): (V, L)) -> Self {
        Self::new(value, label)
    }
}

impl Field {
    pub fn new(name: impl Into<String>, label: impl Into<String>, kind: Kind) -> Self {
        Self { name: name.into(), label: label.into(), help: None, kind, default: None, required: false }
    }

    pub fn text(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, Kind::Text)
    }

    pub fn number(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, Kind::Number(Range::default()))
    }

    pub fn toggle(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, Kind::Toggle)
    }

    pub fn url(name: impl Into<String>, label: impl Into<String>) -> Self {
        Self::new(name, label, Kind::Url)
    }

    pub fn select<C: Into<Choice>>(
        name: impl Into<String>,
        label: impl Into<String>,
        choices: impl IntoIterator<Item = C>,
    ) -> Self {
        Self::new(name, label, Kind::Select(choices.into_iter().map(Into::into).collect()))
    }

    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn default_value(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }

    /// Only whole numbers, for a number field.
    pub fn integer(mut self) -> Self {
        if let Kind::Number(range) = &mut self.kind {
            range.integer = true;
        }
        self
    }

    /// The smallest and largest numbers a number field takes.
    pub fn range(mut self, min: Option<f64>, max: Option<f64>) -> Self {
        if let Kind::Number(range) = &mut self.kind {
            range.min = min;
            range.max = max;
        }
        self
    }
}
