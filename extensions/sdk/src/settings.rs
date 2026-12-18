// SPDX-License-Identifier: MPL-2.0

use std::borrow::Borrow;
use std::collections::BTreeMap;
use std::fmt;
use std::ops::Deref;

use serde_json::{Map as Object, Value};
use url::Url;

use crate::form::{Choice, Each, Field, Kind, Range};

/// A form, as a struct: an extension's settings, or what each person fills in for a notifier.
///
/// Derive it with [`#[derive(Settings)]`](derive@crate::Settings): each field becomes a field on
/// the form, drawn by every client, with its doc comment as help text. `()` is a form without
/// fields, for extensions that don't have settings.
pub trait Settings: Sized {
    #[doc(hidden)]
    fn fields() -> impl Future<Output = Vec<Field>>;

    #[doc(hidden)]
    fn from_values(values: &Object<String, Value>) -> Result<Self, String>;

    #[doc(hidden)]
    fn to_values(&self) -> Object<String, Value>;
}

impl Settings for () {
    async fn fields() -> Vec<Field> {
        Vec::new()
    }

    fn from_values(_: &Object<String, Value>) -> Result<Self, String> {
        Ok(())
    }

    fn to_values(&self) -> Object<String, Value> {
        Object::new()
    }
}

/// A type a [`Settings`] field can have.
///
/// `String`, [`Url`], `bool`, numbers, [`Secret`], [`Map<Library, T>`](Map), enums with
/// [`#[derive(Choices)]`](derive@crate::Choices), and `Option`s of these.
pub trait Setting: Sized {
    #[doc(hidden)]
    fn kind() -> Kind;

    #[doc(hidden)]
    fn required() -> bool {
        true
    }

    /// Reads the value, which is `None` when nothing was saved. Errors finish a sentence that
    /// starts with the field's label, like "should be text".
    #[doc(hidden)]
    fn parse(value: Option<&Value>) -> Result<Self, String>;

    #[doc(hidden)]
    fn to_value(&self) -> Option<Value>;
}

/// A [`Setting`] that can be given for each library, in a [`Map`].
pub trait PerLibrary: Setting {
    #[doc(hidden)]
    fn each() -> Each;
}

const NEEDED: &str = "is needed";

impl Setting for String {
    fn kind() -> Kind {
        Kind::Text
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        match value {
            Some(Value::String(s)) => Ok(s.clone()),
            Some(_) => Err("should be text".into()),
            None => Err(NEEDED.into()),
        }
    }

    fn to_value(&self) -> Option<Value> {
        Some(Value::String(self.clone()))
    }
}

impl PerLibrary for String {
    fn each() -> Each {
        Each::Text
    }
}

impl Setting for Url {
    fn kind() -> Kind {
        Kind::Url
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        let text = String::parse(value)?;
        Url::parse(text.trim()).map_err(|_| "should be a web address, like https://example.com".into())
    }

    fn to_value(&self) -> Option<Value> {
        Some(Value::String(self.to_string()))
    }
}

impl Setting for bool {
    fn kind() -> Kind {
        Kind::Toggle
    }

    fn required() -> bool {
        false
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        match value {
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err("should be on or off".into()),
            None => Ok(false),
        }
    }

    fn to_value(&self) -> Option<Value> {
        Some(Value::Bool(*self))
    }
}

impl PerLibrary for bool {
    fn each() -> Each {
        Each::Toggle
    }
}

/// The range of numbers a type holds, leaving out bounds a form can't hold exactly.
fn range(integer: bool, min: f64, max: f64) -> Range {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    Range { min: (min >= -EXACT).then_some(min), max: (max <= EXACT).then_some(max), integer }
}

fn whole(value: &Value) -> Result<i128, &'static str> {
    if let Some(n) = value.as_i64() {
        return Ok(i128::from(n));
    }
    if let Some(n) = value.as_u64() {
        return Ok(i128::from(n));
    }
    let Some(f) = value.as_f64() else {
        return Err("should be a number");
    };
    if !f.is_finite() || f.fract() != 0.0 {
        return Err("should be a whole number");
    }
    if f >= 0.0 && f < (u64::MAX as f64) {
        Ok(i128::from(f as u64))
    } else if f >= (i64::MIN as f64) && f < 0.0 {
        Ok(i128::from(f as i64))
    } else {
        Err("is out of range")
    }
}

macro_rules! integers {
    ($($t:ty),*) => {$(
        impl Setting for $t {
            fn kind() -> Kind {
                Kind::Number(range(true, <$t>::MIN as f64, <$t>::MAX as f64))
            }

            fn parse(value: Option<&Value>) -> Result<Self, String> {
                let number = value.ok_or(NEEDED)?;
                let n = whole(number)?;
                <$t>::try_from(n).map_err(|_| "is out of range".into())
            }

            fn to_value(&self) -> Option<Value> {
                Some(Value::from(*self))
            }
        }

        impl PerLibrary for $t {
            fn each() -> Each {
                match Self::kind() {
                    Kind::Number(range) => Each::Number(range),
                    _ => unreachable!(),
                }
            }
        }
    )*};
}

integers!(i8, i16, i32, i64, u8, u16, u32, u64);

macro_rules! floats {
    ($($t:ty),*) => {$(
        impl Setting for $t {
            fn kind() -> Kind {
                Kind::Number(Range::default())
            }

            fn parse(value: Option<&Value>) -> Result<Self, String> {
                match value {
                    Some(n) => n.as_f64().map(|n| n as $t).ok_or_else(|| "should be a number".into()),
                    None => Err(NEEDED.into()),
                }
            }

            fn to_value(&self) -> Option<Value> {
                serde_json::Number::from_f64(f64::from(*self)).map(Value::Number)
            }
        }

        impl PerLibrary for $t {
            fn each() -> Each {
                Each::Number(Range::default())
            }
        }
    )*};
}

floats!(f32, f64);

impl<T: Setting> Setting for Option<T> {
    fn kind() -> Kind {
        T::kind()
    }

    fn required() -> bool {
        false
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        match value {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(s)) if s.is_empty() => Ok(None),
            some => T::parse(some).map(Some),
        }
    }

    fn to_value(&self) -> Option<Value> {
        self.as_ref().and_then(T::to_value)
    }
}

/// A setting that's sealed with the server's key, written but never shown again, and only ever
/// handed to the extension. Read it with [`reveal`](Secret::reveal).
///
/// Its `Debug` hides it, so it doesn't end up in logs by accident.
#[derive(Clone, PartialEq, Eq)]
pub struct Secret<T>(T);

impl<T> Secret<T> {
    pub fn new(value: T) -> Self {
        Self(value)
    }

    pub fn reveal(&self) -> &T {
        &self.0
    }

    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T> fmt::Debug for Secret<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

impl<T> From<T> for Secret<T> {
    fn from(value: T) -> Self {
        Self(value)
    }
}

impl<T: Setting> Setting for Secret<T> {
    fn kind() -> Kind {
        Kind::Secret
    }

    fn required() -> bool {
        T::required()
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        T::parse(value).map(Secret)
    }

    fn to_value(&self) -> Option<Value> {
        self.0.to_value()
    }
}

/// A library, by name.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Library(String);

impl Library {
    pub fn new(name: impl Into<String>) -> Self {
        Self(name.into())
    }

    pub fn name(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Library {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Deref for Library {
    type Target = str;

    fn deref(&self) -> &str {
        &self.0
    }
}

impl Borrow<str> for Library {
    fn borrow(&self) -> &str {
        &self.0
    }
}

impl From<&str> for Library {
    fn from(name: &str) -> Self {
        Self(name.into())
    }
}

impl From<String> for Library {
    fn from(name: String) -> Self {
        Self(name)
    }
}

/// A value per library, drawn as a row per library. Libraries without a value are left out, so
/// look them up with `get`.
#[derive(Debug, Clone, PartialEq)]
pub struct Map<K, V>(BTreeMap<K, V>);

impl<K: Ord, V> Map<K, V> {
    pub fn new() -> Self {
        Self(BTreeMap::new())
    }
}

impl<K: Ord, V> Default for Map<K, V> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K, V> Deref for Map<K, V> {
    type Target = BTreeMap<K, V>;

    fn deref(&self) -> &BTreeMap<K, V> {
        &self.0
    }
}

impl<K: Ord, V> FromIterator<(K, V)> for Map<K, V> {
    fn from_iter<I: IntoIterator<Item = (K, V)>>(iter: I) -> Self {
        Self(iter.into_iter().collect())
    }
}

impl<K, V> IntoIterator for Map<K, V> {
    type IntoIter = std::collections::btree_map::IntoIter<K, V>;
    type Item = (K, V);

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a, K, V> IntoIterator for &'a Map<K, V> {
    type IntoIter = std::collections::btree_map::Iter<'a, K, V>;
    type Item = (&'a K, &'a V);

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<V: PerLibrary> Setting for Map<Library, V> {
    fn kind() -> Kind {
        Kind::LibraryMap(V::each())
    }

    fn required() -> bool {
        false
    }

    fn parse(value: Option<&Value>) -> Result<Self, String> {
        let map = match value {
            None | Some(Value::Null) => return Ok(Self::new()),
            Some(Value::Object(map)) => map,
            Some(_) => return Err("should have a value for each library".into()),
        };

        let mut out = BTreeMap::new();
        for (library, value) in map {
            if value.is_null() {
                continue;
            }
            let value = V::parse(Some(value)).map_err(|e| format!("for {library} {e}"))?;
            out.insert(Library(library.clone()), value);
        }
        Ok(Self(out))
    }

    fn to_value(&self) -> Option<Value> {
        let map = self.0.iter().filter_map(|(library, value)| Some((library.0.clone(), value.to_value()?))).collect();
        Some(Value::Object(map))
    }
}

/// An enum whose variants are a select's options. Derive it with
/// [`#[derive(Choices)]`](derive@crate::Choices).
pub trait Choices: Sized {
    #[doc(hidden)]
    fn choices() -> Vec<Choice>;

    #[doc(hidden)]
    fn value(&self) -> &'static str;

    #[doc(hidden)]
    fn from_value(value: &str) -> Option<Self>;
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Setting;

    #[test]
    fn parses_whole_number_floats_as_integers() {
        assert_eq!(u8::parse(Some(&json!(5.0))), Ok(5));
        assert_eq!(i32::parse(Some(&json!(-3.0))), Ok(-3));
        assert_eq!(u64::parse(Some(&json!(-0.0))), Ok(0));
        assert_eq!(i64::parse(Some(&json!(i64::MIN as f64))), Ok(i64::MIN));
        assert_eq!(u64::parse(Some(&json!(9_223_372_036_854_775_808.0))), Ok(1_u64 << 63));

        assert_eq!(u8::parse(Some(&json!(5.5))), Err("should be a whole number".into()));
        assert_eq!(i32::parse(Some(&json!(-3.5))), Err("should be a whole number".into()));
        assert_eq!(u8::parse(Some(&json!("5"))), Err("should be a number".into()));

        assert_eq!(u8::parse(Some(&json!(256.0))), Err("is out of range".into()));
        assert_eq!(u8::parse(Some(&json!(-1.0))), Err("is out of range".into()));
        assert_eq!(i64::parse(Some(&json!(9_223_372_036_854_775_808.0))), Err("is out of range".into()));
        assert_eq!(u64::parse(Some(&json!(18_446_744_073_709_551_616.0))), Err("is out of range".into()));
        assert_eq!(u64::parse(Some(&json!(1e30))), Err("is out of range".into()));
        assert_eq!(i64::parse(Some(&json!(-1e30))), Err("is out of range".into()));
    }
}
