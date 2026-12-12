// SPDX-License-Identifier: AGPL-3.0-or-later

use serde_json::{Value, json};

include!(concat!(env!("OUT_DIR"), "/fields.rs"));

pub fn default_value(kind: &str) -> Value {
    let base = kind.trim_end_matches('!');
    if base.starts_with('[') {
        return json!([]);
    }
    match base {
        "SchemeChoiceInput" => json!({"mode":"SINGLE","single":"grey","light":"grey","dark":"grey"}),
        "Boolean" => json!(false),
        "Int" | "Float" => json!(0),
        "String" | "Duration" => json!(""),
        _ if !options(base).is_empty() => json!(options(base)[0]),
        _ => {
            let mut value = serde_json::Map::new();
            for (key, ty) in fields(base) {
                value.insert((*key).into(), if ty.ends_with('!') { default_value(ty) } else { Value::Null });
            }
            Value::Object(value)
        },
    }
}
