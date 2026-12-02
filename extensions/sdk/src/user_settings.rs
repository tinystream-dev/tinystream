// SPDX-License-Identifier: MPL-2.0

use serde_json::{Map, Value};

use crate::view::{Reply, View};
use crate::{Extension, Result, Setting, User};

/// A section in each person's settings. Mark the impl with [`#[export]`](crate::export).
///
/// ```ignore
/// #[derive(Action)]
/// enum Act {
///     Link,
///     Unlink,
/// }
///
/// #[export]
/// impl UserSettings for Bot {
///     type Action = Act;
///
///     async fn view(&self, user: User) -> Result<View<Act>> {
///         Ok(match accounts::identity_of(user).await? {
///             Some(identity) => view::section("Discord")
///                 .child(view::row("Linked as").detail(identity.name).child(view::button("Unlink", Act::Unlink).danger()))
///                 .into(),
///             None => view::section("Discord").child(view::button("Link", Act::Link).primary()).into(),
///         })
///     }
///
///     async fn act(&self, user: User, action: Act, _: Values) -> Result<Reply<Act>> {
///         match action {
///             Act::Link => Ok(Reply::navigate(self.invite_url())),
///             Act::Unlink => {
///                 accounts::unlink(user).await?;
///                 Ok(Reply::refresh())
///             },
///         }
///     }
/// }
/// ```
#[allow(async_fn_in_trait)]
pub trait UserSettings: Extension + crate::__private::ExportedUserSettings {
    /// What the section's buttons do, from [`#[derive(Action)]`](derive@crate::Action), or `()`
    /// without buttons.
    type Action: Action;

    /// The section as `user` sees it.
    async fn view(&self, user: User) -> Result<View<Self::Action>>;

    /// `user` pressed a button with `action`. `values` holds the view's inputs' values. Without
    /// it, the view is asked for again.
    async fn act(&self, user: User, action: Self::Action, values: Values) -> Result<Reply<Self::Action>> {
        let _ = (user, action, values);
        Ok(Reply::refresh())
    }
}

/// What a view's buttons do: an enum, with [`#[derive(Action)]`](derive@crate::Action). Variants
/// can hold values that read and write as JSON, like `Remove(i64)`.
pub trait Action: Sized {
    #[doc(hidden)]
    fn encode(&self) -> String;

    #[doc(hidden)]
    fn decode(action: &str) -> Option<Self>;
}

impl Action for () {
    fn encode(&self) -> String {
        String::new()
    }

    fn decode(action: &str) -> Option<Self> {
        action.is_empty().then_some(())
    }
}

/// The values of a view's inputs, by name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Values(Map<String, Value>);

impl Values {
    pub fn new() -> Self {
        Self::default()
    }

    /// The value of the input called `name`, read like a settings field: `Option`s are `None`
    /// when it's empty, and other types say it's needed.
    pub fn get<T: Setting>(&self, name: &str) -> Result<T> {
        T::parse(self.0.get(name).filter(|v| !v.is_null())).map_err(|e| anyhow::anyhow!("{name} {e}"))
    }

    /// Sets the value of the input called `name`, as a client would. For tests.
    pub fn with(mut self, name: &str, value: impl Into<Value>) -> Self {
        self.0.insert(name.into(), value.into());
        self
    }
}

impl From<Map<String, Value>> for Values {
    fn from(values: Map<String, Value>) -> Self {
        Self(values)
    }
}
