// SPDX-License-Identifier: AGPL-3.0-or-later

//! The settings forms extensions describe, and checking what's entered in them.

use std::collections::HashSet;

use serde_json::{Map, Value};
use url::Url;

const MOST_FIELDS: usize = 100;
const MOST_CHOICES: usize = 500;

#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Range {
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub integer: bool,
}

/// What each library's value in a library map is.
#[derive(Debug, Clone, PartialEq)]
pub enum PerLibrary {
    Text,
    Number(Range),
    Toggle,
    Select(Vec<Choice>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Number(Range),
    Toggle,
    Url,
    Select(Vec<Choice>),
    Secret,
    LibraryMap(PerLibrary),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub label: String,
    pub help: Option<String>,
    pub kind: Kind,
    pub default: Option<Value>,
    pub required: bool,
}

/// Checks a form an extension described. Errors are meant for the admin.
pub fn check_form(fields: &[Field], libraries: &[String]) -> Result<(), String> {
    if fields.len() > MOST_FIELDS {
        return Err(format!("its form has more than {MOST_FIELDS} fields"));
    }

    let mut names = HashSet::new();
    for field in fields {
        let name_ok = !field.name.is_empty()
            && field.name.len() <= 64
            && field.name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
        if !name_ok {
            return Err(format!("its form has a field called {:?}; use letters, digits, - and _", field.name));
        }
        if !names.insert(field.name.as_str()) {
            return Err(format!("its form has two fields called {}", field.name));
        }
        if field.label.trim().is_empty() {
            return Err(format!("its form's field {} has no label", field.name));
        }

        let range = match &field.kind {
            Kind::Number(range) | Kind::LibraryMap(PerLibrary::Number(range)) => Some(range),
            _ => None,
        };
        if let Some(range) = range {
            if range.min.is_some_and(|n| !n.is_finite()) || range.max.is_some_and(|n| !n.is_finite()) {
                return Err(format!("its form's field {} has a non-finite range", field.name));
            }
            if let (Some(min), Some(max)) = (range.min, range.max)
                && min > max
            {
                return Err(format!("its form's field {} has a range where min is greater than max", field.name));
            }
        }

        let choices = match &field.kind {
            Kind::Select(choices) | Kind::LibraryMap(PerLibrary::Select(choices)) => Some(choices),
            _ => None,
        };
        if let Some(choices) = choices {
            let mut values = HashSet::new();
            if choices.is_empty() || choices.len() > MOST_CHOICES || !choices.iter().all(|c| values.insert(&c.value)) {
                return Err(format!(
                    "its form's field {} should have 1 to {MOST_CHOICES} choices, each with its own value",
                    field.name
                ));
            }
        }

        if let Some(default) = &field.default {
            if field.kind == Kind::Secret {
                return Err(format!("its form's field {} is secret, so it can't have a default", field.name));
            }
            check_value(field, default, libraries).map_err(|e| format!("its form's default for {e}"))?;
        }
    }

    Ok(())
}

/// The names of the secret fields.
pub fn secrets(fields: &[Field]) -> Vec<&str> {
    fields.iter().filter(|f| f.kind == Kind::Secret).map(|f| f.name.as_str()).collect()
}

/// Checks the values in `given` against the form: names it doesn't have, values of the wrong kind,
/// and required fields left empty once `given` is saved over `saved`, the names that have a value.
/// `null` removes a value. Errors are meant for whoever filled the form in.
pub fn check(fields: &[Field], given: &Map<String, Value>, saved: &[&str], libraries: &[String]) -> Result<(), String> {
    for (name, value) in given {
        let Some(field) = fields.iter().find(|f| &f.name == name) else {
            return Err(format!("there's no setting called {name}"));
        };
        if !value.is_null() {
            check_value(field, value, libraries)?;
        }
    }

    for field in fields.iter().filter(|f| f.required && f.default.is_none()) {
        let filled = match given.get(&field.name) {
            Some(value) => !value.is_null(),
            None => saved.contains(&field.name.as_str()),
        };
        if !filled {
            return Err(format!("{} is needed", field.label));
        }
    }

    Ok(())
}

/// Normalizes validated values against the form, turning whole-number floats in integer fields
/// into integer JSON numbers.
pub fn normalize(fields: &[Field], values: &Map<String, Value>) -> Map<String, Value> {
    values
        .iter()
        .map(|(name, value)| {
            let value = match fields.iter().find(|f| &f.name == name) {
                Some(field) if !value.is_null() => normalize_value(field, value),
                _ => value.clone(),
            };
            (name.clone(), value)
        })
        .collect()
}

fn normalize_value(field: &Field, value: &Value) -> Value {
    match &field.kind {
        Kind::Number(range) if range.integer => normalize_integer(value),
        Kind::LibraryMap(PerLibrary::Number(range)) if range.integer => match value.as_object() {
            Some(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), normalize_integer(v))).collect()),
            None => value.clone(),
        },
        _ => value.clone(),
    }
}

fn normalize_integer(value: &Value) -> Value {
    if value.is_i64() || value.is_u64() {
        return value.clone();
    }
    if let Some(f) = value.as_f64()
        && f.is_finite()
        && f.fract() == 0.0
    {
        if f >= 0.0 && f < (u64::MAX as f64) {
            return Value::from(f as u64);
        }
        if f >= (i64::MIN as f64) && f < 0.0 {
            return Value::from(f as i64);
        }
    }
    value.clone()
}

/// Checks one value against its field.
pub fn check_value(field: &Field, value: &Value, libraries: &[String]) -> Result<(), String> {
    let label = &field.label;

    match &field.kind {
        Kind::Text | Kind::Secret => text(label, value),
        Kind::Number(range) => number(label, value, range),
        Kind::Toggle => toggle(label, value),
        Kind::Select(choices) => select(label, value, choices),
        Kind::Url => {
            let url = value.as_str().and_then(|s| Url::parse(s.trim()).ok());
            match url {
                Some(url) if matches!(url.scheme(), "http" | "https") && url.host().is_some() => Ok(()),
                _ => Err(format!("{label} should be a web address, like https://example.com")),
            }
        },
        Kind::LibraryMap(each) => {
            let Some(map) = value.as_object() else {
                return Err(format!("{label} should have a value for each library"));
            };
            for (library, value) in map {
                if !libraries.contains(library) {
                    return Err(format!("{label} has a value for {library}, which isn't a library"));
                }
                let label = format!("{label} for {library}");
                match each {
                    PerLibrary::Text => text(&label, value)?,
                    PerLibrary::Number(range) => number(&label, value, range)?,
                    PerLibrary::Toggle => toggle(&label, value)?,
                    PerLibrary::Select(choices) => select(&label, value, choices)?,
                }
            }
            Ok(())
        },
    }
}

fn text(label: &str, value: &Value) -> Result<(), String> {
    match value.as_str() {
        Some(s) if s.len() <= 64 << 10 => Ok(()),
        Some(_) => Err(format!("{label} is too long")),
        None => Err(format!("{label} should be text")),
    }
}

fn number(label: &str, value: &Value, range: &Range) -> Result<(), String> {
    let Some(n) = value.as_f64() else { return Err(format!("{label} should be a number")) };

    if range.integer && n.fract() != 0.0 {
        return Err(format!("{label} should be a whole number"));
    }
    match (range.min, range.max) {
        (Some(min), _) if n < min => Err(format!("{label} should be at least {min}")),
        (_, Some(max)) if n > max => Err(format!("{label} should be at most {max}")),
        _ if range.integer && !value.is_i64() && !value.is_u64() && (n < i64::MIN as f64 || n >= u64::MAX as f64) => {
            Err(format!("{label} is out of range"))
        },
        _ => Ok(()),
    }
}

fn toggle(label: &str, value: &Value) -> Result<(), String> {
    if value.is_boolean() { Ok(()) } else { Err(format!("{label} should be on or off")) }
}

fn select(label: &str, value: &Value, choices: &[Choice]) -> Result<(), String> {
    match value.as_str() {
        Some(s) if choices.iter().any(|c| c.value == s) => Ok(()),
        _ => Err(format!("{label} should be one of its choices")),
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn field(name: &str, kind: Kind) -> Field {
        Field { name: name.into(), label: name.into(), help: None, kind, default: None, required: false }
    }

    fn form() -> Vec<Field> {
        let choices =
            vec![Choice { value: "a".into(), label: "A".into() }, Choice { value: "b".into(), label: "B".into() }];
        vec![
            Field { required: true, ..field("server", Kind::Url) },
            field("token", Kind::Secret),
            field("count", Kind::Number(Range { min: Some(1.0), max: None, integer: true })),
            field("mode", Kind::Select(choices)),
            field("notify", Kind::LibraryMap(PerLibrary::Toggle)),
        ]
    }

    fn libraries() -> Vec<String> {
        vec!["Anime".into(), "Movies".into()]
    }

    fn checked(given: Value, saved: &[&str]) -> Result<(), String> {
        check(&form(), given.as_object().unwrap(), saved, &libraries())
    }

    #[test]
    fn takes_what_fits() {
        let given =
            json!({"server": "https://ntfy.sh", "token": "x", "count": 3, "mode": "b", "notify": {"Anime": true}});
        checked(given, &[]).unwrap();
        checked(json!({"count": null}), &["server"]).unwrap();
        assert_eq!(secrets(&form()), ["token"]);
    }

    #[test]
    fn refuses_what_doesnt() {
        let e = |given: Value| checked(given, &["server"]).unwrap_err();
        assert!(e(json!({"colour": "red"})).contains("no setting called colour"));
        assert!(e(json!({"server": "ftp://x"})).contains("web address"));
        assert!(e(json!({"count": 1.5})).contains("whole number"));
        assert!(e(json!({"count": 0})).contains("at least 1"));
        assert!(e(json!({"mode": "c"})).contains("choices"));
        assert!(e(json!({"notify": {"Books": true}})).contains("isn't a library"));
        assert!(e(json!({"notify": {"Anime": "yes"}})).contains("notify for Anime should be on or off"));
        assert!(e(json!({"server": null})).contains("server is needed"));
        assert!(checked(json!({}), &[]).unwrap_err().contains("server is needed"));
    }

    #[test]
    fn checks_forms() {
        check_form(&form(), &libraries()).unwrap();

        let twice = vec![field("a", Kind::Text), field("a", Kind::Toggle)];
        assert!(check_form(&twice, &[]).unwrap_err().contains("two fields"));

        let bad_default = vec![Field { default: Some(json!("on")), ..field("a", Kind::Toggle) }];
        assert!(check_form(&bad_default, &[]).unwrap_err().contains("default for a"));

        let no_choices = vec![field("a", Kind::Select(Vec::new()))];
        assert!(check_form(&no_choices, &[]).is_err());

        let secret_default = vec![Field { default: Some(json!("x")), ..field("a", Kind::Secret) }];
        assert!(check_form(&secret_default, &[]).is_err());

        let equal_bounds = vec![field("a", Kind::Number(Range { min: Some(5.0), max: Some(5.0), integer: true }))];
        check_form(&equal_bounds, &[]).unwrap();

        let bad_ranges = [
            Range { min: Some(f64::NAN), max: None, integer: false },
            Range { min: None, max: Some(f64::NAN), integer: false },
            Range { min: Some(f64::NEG_INFINITY), max: None, integer: false },
            Range { min: None, max: Some(f64::INFINITY), integer: false },
            Range { min: Some(10.0), max: Some(5.0), integer: true },
        ];
        for range in bad_ranges {
            assert!(check_form(&[field("a", Kind::Number(range))], &[]).is_err());
            assert!(check_form(&[field("a", Kind::LibraryMap(PerLibrary::Number(range)))], &[]).is_err());
        }
    }

    #[test]
    fn normalizes_whole_number_floats() {
        let fields = vec![
            field("count", Kind::Number(Range { min: None, max: None, integer: true })),
            field("offset", Kind::Number(Range { min: None, max: None, integer: true })),
            field("zero", Kind::Number(Range { min: None, max: None, integer: true })),
            field("ratio", Kind::Number(Range { min: None, max: None, integer: false })),
            field("per_lib", Kind::LibraryMap(PerLibrary::Number(Range { min: None, max: None, integer: true }))),
        ];
        let given = json!({
            "count": 5.0,
            "offset": -3.0,
            "zero": -0.0,
            "ratio": 5.0,
            "per_lib": {"Anime": 5.0, "Movies": -3.0},
        });
        let map = given.as_object().unwrap();
        check(&fields, map, &[], &libraries()).unwrap();

        let normalized = normalize(&fields, map);
        assert_eq!(normalized["count"].as_u64(), Some(5));
        assert_eq!(normalized["count"].to_string(), "5");
        assert_eq!(normalized["offset"].as_i64(), Some(-3));
        assert_eq!(normalized["offset"].to_string(), "-3");
        assert_eq!(normalized["zero"].as_u64(), Some(0));
        assert_eq!(normalized["zero"].to_string(), "0");
        assert!(normalized["ratio"].is_f64());
        assert_eq!(normalized["per_lib"]["Anime"].as_u64(), Some(5));
        assert_eq!(normalized["per_lib"]["Movies"].as_i64(), Some(-3));

        assert!(
            check(&fields, json!({"count": 5.5}).as_object().unwrap(), &[], &libraries())
                .unwrap_err()
                .contains("whole number")
        );
        assert!(
            check(&fields, json!({"count": 1e30}).as_object().unwrap(), &[], &libraries())
                .unwrap_err()
                .contains("out of range")
        );
        assert!(
            check(&fields, json!({"count": -1e30}).as_object().unwrap(), &[], &libraries())
                .unwrap_err()
                .contains("out of range")
        );
        assert!(
            check(&fields, json!({"count": 18446744073709551616.0}).as_object().unwrap(), &[], &libraries())
                .unwrap_err()
                .contains("out of range")
        );
        check(&fields, json!({"count": u64::MAX}).as_object().unwrap(), &[], &libraries()).unwrap();
    }
}
