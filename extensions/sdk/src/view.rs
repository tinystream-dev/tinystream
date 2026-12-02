// SPDX-License-Identifier: MPL-2.0

//! Views: what an extension shows in tinystream's clients, built only from tinystream's own
//! components, which every client draws natively.
//!
//! Buttons carry the extension's own action type, `A`, an enum with
//! [`#[derive(Action)]`](derive@crate::Action), so a view only holds actions the extension knows.
//!
//! ```ignore
//! let view = view::section("Discord")
//!     .description("Link your Discord account to request shows from the bot.")
//!     .child(view::row("Linked as").detail(name))
//!     .child(view::button("Unlink", Act::Unlink).danger());
//! ```

use serde::Serialize;
use serde_json::Value;

use crate::User;
use crate::form::Field;

/// A view: its top-level parts, in order.
#[derive(Debug, Clone, PartialEq)]
pub struct View<A> {
    nodes: Vec<Node<A>>,
}

/// A part of a view.
#[derive(Debug, Clone, PartialEq)]
pub enum Node<A> {
    Section(Section<A>),
    List(List<A>),
    Row(Row<A>),
    Text(String),
    Notice(Notice),
    Button(Button<A>),
    Input(Input),
}

/// A group of parts with a title, which clients draw as a card.
#[derive(Debug, Clone, PartialEq)]
pub struct Section<A> {
    pub title: Option<String>,
    pub description: Option<String>,
    pub children: Vec<Node<A>>,
}

/// Rows drawn as one list.
#[derive(Debug, Clone, PartialEq)]
pub struct List<A> {
    pub rows: Vec<Node<A>>,
}

/// A label with a detail, and buttons or inputs at its end.
#[derive(Debug, Clone, PartialEq)]
pub struct Row<A> {
    pub label: String,
    pub detail: Option<String>,
    pub children: Vec<Node<A>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Success,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub level: Level,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    Normal,
    Primary,
    /// For things that can't be undone, like unlinking an account.
    Danger,
}

/// A button. Pressing it hands its action to [`UserSettings::act`](crate::UserSettings::act), with
/// the values of the view's inputs.
#[derive(Debug, Clone, PartialEq)]
pub struct Button<A> {
    pub label: String,
    pub action: A,
    pub style: Style,
}

/// A form field in a view. Its value goes to the extension with the action of the button pressed.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub field: Field,
    /// The value it shows.
    pub value: Option<Value>,
}

/// A section titled `title`.
pub fn section<A>(title: impl Into<String>) -> Section<A> {
    Section { title: Some(title.into()), description: None, children: Vec::new() }
}

/// A section without a title.
pub fn group<A>() -> Section<A> {
    Section { title: None, description: None, children: Vec::new() }
}

pub fn list<A>() -> List<A> {
    List { rows: Vec::new() }
}

pub fn row<A>(label: impl Into<String>) -> Row<A> {
    Row { label: label.into(), detail: None, children: Vec::new() }
}

pub fn text<A>(text: impl Into<String>) -> Node<A> {
    Node::Text(text.into())
}

pub fn notice<A>(level: Level, text: impl Into<String>) -> Node<A> {
    Node::Notice(Notice { level, text: text.into() })
}

pub fn info<A>(text: impl Into<String>) -> Node<A> {
    notice(Level::Info, text)
}

pub fn success<A>(text: impl Into<String>) -> Node<A> {
    notice(Level::Success, text)
}

pub fn warning<A>(text: impl Into<String>) -> Node<A> {
    notice(Level::Warning, text)
}

pub fn error<A>(text: impl Into<String>) -> Node<A> {
    notice(Level::Error, text)
}

pub fn button<A>(label: impl Into<String>, action: A) -> Button<A> {
    Button { label: label.into(), action, style: Style::Normal }
}

/// An input for `field`, like `Field::toggle("loud", "Loud")`.
pub fn input(field: Field) -> Input {
    Input { field, value: None }
}

impl<A> Section<A> {
    pub fn description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn child(mut self, child: impl Into<Node<A>>) -> Self {
        self.children.push(child.into());
        self
    }

    pub fn children<N: Into<Node<A>>>(mut self, children: impl IntoIterator<Item = N>) -> Self {
        self.children.extend(children.into_iter().map(Into::into));
        self
    }
}

impl<A> List<A> {
    pub fn row(mut self, row: impl Into<Node<A>>) -> Self {
        self.rows.push(row.into());
        self
    }

    pub fn rows<N: Into<Node<A>>>(mut self, rows: impl IntoIterator<Item = N>) -> Self {
        self.rows.extend(rows.into_iter().map(Into::into));
        self
    }
}

impl<A> Row<A> {
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    pub fn child(mut self, child: impl Into<Node<A>>) -> Self {
        self.children.push(child.into());
        self
    }
}

impl<A> Button<A> {
    pub fn primary(mut self) -> Self {
        self.style = Style::Primary;
        self
    }

    pub fn danger(mut self) -> Self {
        self.style = Style::Danger;
        self
    }
}

impl Input {
    /// The value it shows.
    pub fn value(mut self, value: impl Serialize) -> Self {
        self.value = serde_json::to_value(value).ok().filter(|v| !v.is_null());
        self
    }
}

macro_rules! node {
    ($($variant:ident($ty:ty)),*) => {$(
        impl<A> From<$ty> for Node<A> {
            fn from(part: $ty) -> Self {
                Node::$variant(part)
            }
        }

        impl<A> From<$ty> for View<A> {
            fn from(part: $ty) -> Self {
                View { nodes: vec![Node::$variant(part)] }
            }
        }
    )*};
}

node!(Section(Section<A>), List(List<A>), Row(Row<A>), Notice(Notice), Button(Button<A>), Input(Input));

impl<A> From<Node<A>> for View<A> {
    fn from(node: Node<A>) -> Self {
        View { nodes: vec![node] }
    }
}

impl<A> From<Vec<Node<A>>> for View<A> {
    fn from(nodes: Vec<Node<A>>) -> Self {
        View { nodes }
    }
}

impl<A> Default for View<A> {
    fn default() -> Self {
        Self::new()
    }
}

impl<A, N: Into<Node<A>>> FromIterator<N> for View<A> {
    fn from_iter<I: IntoIterator<Item = N>>(iter: I) -> Self {
        View { nodes: iter.into_iter().map(Into::into).collect() }
    }
}

impl<A> View<A> {
    pub fn new() -> Self {
        View { nodes: Vec::new() }
    }

    pub fn push(mut self, node: impl Into<Node<A>>) -> Self {
        self.nodes.push(node.into());
        self
    }

    /// Its top-level parts.
    pub fn nodes(&self) -> &[Node<A>] {
        &self.nodes
    }

    /// Every part, depth first, each with the index of the part it sits in.
    pub fn flatten(&self) -> Vec<(Option<u32>, &Node<A>)> {
        fn walk<'a, A>(nodes: &'a [Node<A>], parent: Option<u32>, out: &mut Vec<(Option<u32>, &'a Node<A>)>) {
            for node in nodes {
                let at = out.len() as u32;
                out.push((parent, node));
                match node {
                    Node::Section(s) => walk(&s.children, Some(at), out),
                    Node::List(l) => walk(&l.rows, Some(at), out),
                    Node::Row(r) => walk(&r.children, Some(at), out),
                    _ => {},
                }
            }
        }

        let mut out = Vec::new();
        walk(&self.nodes, None, &mut out);
        out
    }

    /// Every piece of text in it: titles, labels, details, text and notices, in order. For tests.
    pub fn texts(&self) -> Vec<&str> {
        let mut out = Vec::new();
        for (_, node) in self.flatten() {
            match node {
                Node::Section(s) => out.extend(s.title.iter().chain(&s.description).map(String::as_str)),
                Node::Row(r) => out.extend(std::iter::once(r.label.as_str()).chain(r.detail.as_deref())),
                Node::Text(t) => out.push(t.as_str()),
                Node::Notice(n) => out.push(n.text.as_str()),
                Node::Button(b) => out.push(b.label.as_str()),
                Node::Input(i) => out.push(i.field.label.as_str()),
                Node::List(_) => {},
            }
        }
        out
    }

    /// Whether any of its text contains `needle`. For tests.
    pub fn shows(&self, needle: &str) -> bool {
        self.texts().iter().any(|t| t.contains(needle))
    }

    /// The action of the button labelled `label`. For tests.
    pub fn button(&self, label: &str) -> Option<&A> {
        self.flatten().into_iter().find_map(|(_, node)| match node {
            Node::Button(b) if b.label == label => Some(&b.action),
            _ => None,
        })
    }
}

/// What happens after a button was pressed.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply<A> {
    /// The view is asked for again.
    Refresh,
    /// This view is shown instead.
    Replace(View<A>),
    /// Opens a tinystream path like `/requests`, or an absolute URL.
    Navigate(String),
    /// A short message that goes away by itself.
    Toast(String),
}

impl<A> Reply<A> {
    pub fn refresh() -> Self {
        Reply::Refresh
    }

    pub fn replace(view: impl Into<View<A>>) -> Self {
        Reply::Replace(view.into())
    }

    pub fn navigate(to: impl Into<String>) -> Self {
        Reply::Navigate(to.into())
    }

    pub fn toast(message: impl Into<String>) -> Self {
        Reply::Toast(message.into())
    }
}

/// Says the extension's section in `user`'s settings changed, so clients showing it ask for it
/// again.
pub fn changed(user: User) {
    crate::sys::view_changed(Some(user.id()));
}

/// Says the extension's section changed in everyone's settings.
pub fn changed_for_everyone() {
    crate::sys::view_changed(None);
}
