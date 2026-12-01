// SPDX-License-Identifier: MPL-2.0

//! Outgoing HTTP, to the hosts the extension lists under `http` in its `Cargo.toml`.
//!
//! ```ignore
//! let release: Release = http::get("https://api.example.com/releases/latest")
//!     .bearer(token.reveal())
//!     .send()
//!     .await?
//!     .error_for_status()?
//!     .json()?;
//! ```

use std::fmt;

use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;

use crate::Result;

/// A request, as tinystream sends it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    /// Header names and values, in order. A name can appear more than once.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// The first value of the header called `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }

    /// The body, as text.
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    /// The body, read as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }
}

/// A whole response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// Whether the status is 2xx.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// The first value of the header called `name`, in any case.
    pub fn header(&self, name: &str) -> Option<&str> {
        header(&self.headers, name)
    }

    /// The body, which has to be UTF-8.
    pub fn text(&self) -> Result<String> {
        Ok(String::from_utf8(self.body.clone())?)
    }

    /// The body, read as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        Ok(serde_json::from_slice(&self.body)?)
    }

    /// The response, or an error when its status isn't 2xx.
    pub fn error_for_status(self) -> std::result::Result<Self, StatusError> {
        if self.is_success() {
            Ok(self)
        } else {
            let body = String::from_utf8_lossy(&self.body);
            let body: String = body.chars().take(200).collect();
            Err(StatusError { status: self.status, body })
        }
    }
}

/// A response whose status isn't 2xx.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusError {
    pub status: u16,
    /// The start of its body.
    pub body: String,
}

impl fmt::Display for StatusError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.body.trim() {
            "" => write!(f, "the server answered {}", self.status),
            body => write!(f, "the server answered {}: {body}", self.status),
        }
    }
}

impl std::error::Error for StatusError {}

fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
}

/// What a request can be sent to: a [`Url`], or text that reads as one.
pub trait IntoUrl {
    fn into_url(self) -> std::result::Result<Url, url::ParseError>;
}

impl IntoUrl for Url {
    fn into_url(self) -> std::result::Result<Url, url::ParseError> {
        Ok(self)
    }
}

impl IntoUrl for &Url {
    fn into_url(self) -> std::result::Result<Url, url::ParseError> {
        Ok(self.clone())
    }
}

impl IntoUrl for &str {
    fn into_url(self) -> std::result::Result<Url, url::ParseError> {
        Url::parse(self)
    }
}

impl IntoUrl for String {
    fn into_url(self) -> std::result::Result<Url, url::ParseError> {
        Url::parse(&self)
    }
}

impl IntoUrl for &String {
    fn into_url(self) -> std::result::Result<Url, url::ParseError> {
        Url::parse(self)
    }
}

/// A request's body. `None` is an empty one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Body(Vec<u8>);

impl Body {
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn into_bytes(self) -> Vec<u8> {
        self.0
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl From<&[u8]> for Body {
    fn from(bytes: &[u8]) -> Self {
        Self(bytes.to_vec())
    }
}

impl From<String> for Body {
    fn from(text: String) -> Self {
        Self(text.into_bytes())
    }
}

impl From<&String> for Body {
    fn from(text: &String) -> Self {
        Self(text.as_bytes().to_vec())
    }
}

impl From<&str> for Body {
    fn from(text: &str) -> Self {
        Self(text.as_bytes().to_vec())
    }
}

impl<T: Into<Body>> From<Option<T>> for Body {
    fn from(body: Option<T>) -> Self {
        body.map(Into::into).unwrap_or_default()
    }
}

/// A request being put together. Send it with [`send`](RequestBuilder::send).
#[must_use = "a request does nothing until it's sent"]
pub struct RequestBuilder {
    method: String,
    url: std::result::Result<Url, url::ParseError>,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    error: Option<anyhow::Error>,
}

/// A request with any method, like `"PROPFIND"`.
pub fn request(method: impl Into<String>, url: impl IntoUrl) -> RequestBuilder {
    RequestBuilder { method: method.into(), url: url.into_url(), headers: Vec::new(), body: Vec::new(), error: None }
}

pub fn get(url: impl IntoUrl) -> RequestBuilder {
    request("GET", url)
}

pub fn post(url: impl IntoUrl) -> RequestBuilder {
    request("POST", url)
}

pub fn put(url: impl IntoUrl) -> RequestBuilder {
    request("PUT", url)
}

pub fn patch(url: impl IntoUrl) -> RequestBuilder {
    request("PATCH", url)
}

pub fn delete(url: impl IntoUrl) -> RequestBuilder {
    request("DELETE", url)
}

pub fn head(url: impl IntoUrl) -> RequestBuilder {
    request("HEAD", url)
}

impl RequestBuilder {
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Authorizes it with a bearer token.
    pub fn bearer(self, token: impl fmt::Display) -> Self {
        self.header("Authorization", format!("Bearer {token}"))
    }

    /// Adds `pairs` to the URL's query.
    pub fn query<K: AsRef<str>, V: AsRef<str>>(mut self, pairs: &[(K, V)]) -> Self {
        if let Ok(url) = &mut self.url {
            let mut query = url.query_pairs_mut();
            for (k, v) in pairs {
                query.append_pair(k.as_ref(), v.as_ref());
            }
        }
        self
    }

    pub fn body(mut self, body: impl Into<Body>) -> Self {
        self.body = body.into().0;
        self
    }

    /// Sends `value` as JSON.
    pub fn json<T: Serialize + ?Sized>(mut self, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(body) => self.body = body,
            Err(e) => self.error = Some(e.into()),
        }
        self.header("Content-Type", "application/json")
    }

    /// Sends `pairs` as a form, `application/x-www-form-urlencoded`.
    pub fn form<K: AsRef<str>, V: AsRef<str>>(mut self, pairs: &[(K, V)]) -> Self {
        let mut form = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in pairs {
            form.append_pair(k.as_ref(), v.as_ref());
        }
        self.body = form.finish().into_bytes();
        self.header("Content-Type", "application/x-www-form-urlencoded")
    }

    /// Sends the request and waits for the whole response. Redirects are only followed to hosts
    /// the extension may reach; others come back as they are.
    pub async fn send(self) -> Result<Response> {
        if let Some(error) = self.error {
            return Err(error);
        }
        let url = self.url?;
        let request = Request { method: self.method, url: url.into(), headers: self.headers, body: self.body };
        Ok(crate::sys::http_send(request).await?)
    }
}
