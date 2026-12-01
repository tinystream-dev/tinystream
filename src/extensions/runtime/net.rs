// SPDX-License-Identifier: AGPL-3.0-or-later

//! Outgoing HTTP, sent by tinystream and limited to approved hosts.

use std::sync::Arc;
use std::time::Duration;

use url::Url;

use super::bindings::tinystream::ext::http;
use super::bindings::tinystream::ext::types::Error;
use super::host::{Context, allowed};

const LARGEST_RESPONSE: usize = 16 << 20;

pub fn client(hosts: Arc<Vec<String>>) -> anyhow::Result<reqwest::Client> {
    let policy = reqwest::redirect::Policy::custom(move |attempt| {
        if attempt.previous().len() >= 10 || !allowed(&hosts, attempt.url()) {
            attempt.stop()
        } else {
            attempt.follow()
        }
    });

    Ok(reqwest::Client::builder()
        .user_agent(concat!("tinystream/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(30))
        .redirect(policy)
        .build()?)
}

fn target(url: &str, schemes: [&str; 2], hosts: &[String]) -> Result<Url, Error> {
    let url = Url::parse(url).map_err(|e| Error::Refused(format!("{url:?} isn't a URL: {e}")))?;

    if !schemes.contains(&url.scheme()) {
        return Err(Error::Refused(format!("only {} URLs work here", schemes.join(" and "))));
    }

    if !allowed(hosts, &url) {
        return Err(Error::Denied(format!(
            "this extension wasn't allowed to reach {}",
            url.host_str().unwrap_or_default()
        )));
    }

    Ok(url)
}

pub async fn send(host: &Context, request: http::Request) -> Result<http::Response, Error> {
    let url = target(&request.url, ["https", "http"], &host.http_hosts)?;
    let method = reqwest::Method::from_bytes(request.method.as_bytes())
        .map_err(|_| Error::Refused(format!("{:?} isn't an HTTP method", request.method)))?;

    let mut builder = host.http.request(method, url);
    for (name, value) in request.headers {
        builder = builder.header(name, value);
    }

    let mut response = builder.body(request.body).send().await.map_err(failed)?;
    let status = response.status().as_u16();
    let headers = response
        .headers()
        .iter()
        .map(|(name, value)| (name.to_string(), String::from_utf8_lossy(value.as_bytes()).into_owned()))
        .collect();

    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(failed)? {
        if body.len() + chunk.len() > LARGEST_RESPONSE {
            return Err(Error::Refused("the response is bigger than 16 MiB".into()));
        }
        body.extend_from_slice(&chunk);
    }

    Ok(http::Response { status, headers, body })
}

fn failed(e: reqwest::Error) -> Error {
    if e.is_builder() { Error::Refused(format!("{e}")) } else { Error::Failed(format!("{e}")) }
}
