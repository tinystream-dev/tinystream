// SPDX-License-Identifier: MPL-2.0

//! The exports of each registry, implemented for an extension's type. `#[export]` hands them to
//! the registry's export macro.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use serde_json::Value;

use super::bindings::{lifecycle, settings};
use super::wasm::field;
use crate::{Extension, Settings};

thread_local! {
    /// The running extension, once `start` gave it.
    static RUNNING: RefCell<Option<Rc<dyn Any>>> = const { RefCell::new(None) };
}

/// Reads a form's values, sent as a JSON object.
pub(crate) fn values<S: Settings>(json: &str) -> Result<S, String> {
    let values: Value = serde_json::from_str(json).map_err(|e| format!("the values aren't JSON: {e}"))?;
    let Value::Object(values) = values else { return Err("the values aren't a JSON object".into()) };
    S::from_values(&values)
}

pub struct Lifecycle<T>(PhantomData<T>);

impl<T: Extension> lifecycle::exports::tinystream::ext::lifecycle::Guest for Lifecycle<T> {
    async fn start(settings: String) -> Result<(), String> {
        let settings = values::<T::Settings>(&settings)?;
        let extension = T::start(settings).await.map_err(|e| crate::error::shown(&e))?;
        RUNNING.with(|r| *r.borrow_mut() = Some(Rc::new(extension)));
        Ok(())
    }
}

pub struct SettingsPage<T>(PhantomData<T>);

impl<T: Extension> settings::exports::tinystream::ext::settings::Guest for SettingsPage<T> {
    async fn schema() -> Vec<settings::exports::tinystream::ext::settings::Field> {
        T::Settings::fields().await.into_iter().map(field).collect()
    }
}
