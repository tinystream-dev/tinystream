// SPDX-License-Identifier: AGPL-3.0-or-later

use std::collections::HashMap;
use std::error::Error;

use async_graphql::http::{MultipartOptions, receive_body};
use async_graphql::{BatchRequest, ParseRequestError, UploadValue};
use async_graphql_axum::rejection::GraphQLRejection;
use axum::body::{Body, to_bytes};
use axum::extract::Request;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::LengthLimitError;
use mime_guess::Mime;
use multer::{Constraints, Multipart, SizeLimit};

use crate::auth::User;
use crate::library::ARTWORK_MAX;

const MIB: usize = 1024 * 1024;
const JSON_LIMIT: usize = 2 * MIB;
const ADMIN_FILE_LIMIT: usize =
    if crate::extensions::MAX_SIZE > ARTWORK_MAX { crate::extensions::MAX_SIZE } else { ARTWORK_MAX };
const ONE_FILE: &str = "only one file can be uploaded at a time";

pub(super) async fn graphql_request(req: Request, user: Option<&User>) -> Result<async_graphql::Request, Response> {
    let (parts, body) = req.into_parts();
    let content_type = parts.headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok());
    let mime =
        content_type.map(str::parse::<Mime>).transpose().map_err(|e| GraphQLRejection(e.into()).into_response())?;

    if let Some(mime) = mime.as_ref().filter(|mime| mime.type_().as_str() == "multipart") {
        let user = user.ok_or_else(|| StatusCode::UNAUTHORIZED.into_response())?;
        let limit = if user.is_admin { ADMIN_FILE_LIMIT } else { ARTWORK_MAX };
        return multipart_request(body, mime, limit).await.map_err(|e| GraphQLRejection(e).into_response());
    }

    let body = to_bytes(body, JSON_LIMIT).await.map_err(|e| {
        if e.source().is_some_and(|source| source.is::<LengthLimitError>()) {
            StatusCode::PAYLOAD_TOO_LARGE.into_response()
        } else {
            StatusCode::BAD_REQUEST.into_response()
        }
    })?;

    receive_body(content_type, body.as_ref(), MultipartOptions::default())
        .await
        .map_err(|e| GraphQLRejection(e).into_response())
}

async fn multipart_request(
    body: Body,
    mime: &Mime,
    file_limit: usize,
) -> Result<async_graphql::Request, ParseRequestError> {
    let boundary = mime.get_param("boundary").ok_or(multer::Error::NoBoundary)?.as_str();
    let sizes = SizeLimit::new().whole_stream((file_limit + MIB) as u64).per_field(file_limit as u64);
    let mut parts =
        Multipart::with_constraints(body.into_data_stream(), boundary, Constraints::new().size_limit(sizes));
    let mut request = None;
    let mut map: Option<HashMap<String, Vec<String>>> = None;
    let mut file = None;

    while let Some(field) = parts.next_field().await? {
        match (field.name(), field.file_name()) {
            (Some("operations"), _) => {
                request = Some(
                    serde_json::from_slice::<BatchRequest>(&field.bytes().await?)
                        .map_err(|e| ParseRequestError::InvalidRequest(Box::new(e)))?,
                );
            },
            (Some("map"), _) => {
                map = Some(
                    serde_json::from_slice(&field.bytes().await?)
                        .map_err(|e| ParseRequestError::InvalidFilesMap(Box::new(e)))?,
                );
            },
            (Some(name), Some(filename)) => {
                if file.is_some() {
                    return Err(ParseRequestError::InvalidRequest(ONE_FILE.into()));
                }

                let name = name.to_owned();
                let filename = filename.to_owned();
                let content_type = field.content_type().map(ToString::to_string);
                let content = field.bytes().await?;
                file = Some((name, UploadValue { filename, content_type, content }));
            },
            _ => {},
        }
    }

    let mut request = request.ok_or(ParseRequestError::MissingOperatorsPart)?.into_single()?;
    let mut map = map.ok_or(ParseRequestError::MissingMapPart)?;

    if let Some((name, upload)) = file
        && let Some(paths) = map.remove(&name)
    {
        for path in paths {
            request.set_upload(&path, upload.try_clone()?);
            if request.uploads.len() > 1 {
                return Err(ParseRequestError::InvalidRequest(ONE_FILE.into()));
            }
        }
    }

    if !map.is_empty() {
        return Err(ParseRequestError::MissingFiles);
    }

    Ok(request)
}

#[cfg(test)]
mod tests {
    use axum::body::Body;
    use axum::http::Request as HttpRequest;

    use super::*;

    fn user(is_admin: bool) -> User {
        User {
            id: 1,
            handle: "member".into(),
            username: "Member".into(),
            is_admin,
            avatar: None,
            permissions: Default::default(),
        }
    }

    fn multipart(sizes: &[usize]) -> Request {
        let map = if sizes.len() == 1 {
            r#"{"0":["variables.image"]}"#
        } else {
            r#"{"0":["variables.image"],"1":["variables.other"]}"#
        };

        let mut body = format!(
            "--test\r\nContent-Disposition: form-data; name=\"operations\"\r\n\r\n{{\"query\":\"mutation($image:Upload,$other:Upload){{upload(image:$image)}}\",\"variables\":{{\"image\":null,\"other\":null}}}}\r\n--test\r\nContent-Disposition: form-data; name=\"map\"\r\n\r\n{map}\r\n"
        );

        for (i, size) in sizes.iter().enumerate() {
            body.push_str(&format!(
                "--test\r\nContent-Disposition: form-data; name=\"{i}\"; filename=\"image.png\"\r\nContent-Type: image/png\r\n\r\n{}\r\n",
                "x".repeat(*size)
            ));
        }

        body.push_str("--test--\r\n");

        HttpRequest::builder()
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=test")
            .body(Body::from(body))
            .unwrap()
    }

    #[tokio::test]
    async fn request_body_is_bounded_without_content_length() {
        let req = HttpRequest::builder().body(Body::from(vec![0; JSON_LIMIT + 1])).unwrap();
        assert_eq!(graphql_request(req, None).await.err().unwrap().status(), StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn body_read_errors_are_bad_requests() {
        let body = Body::from_stream(futures::stream::once(async {
            Err::<bytes::Bytes, _>(std::io::Error::from(std::io::ErrorKind::ConnectionReset))
        }));
        let req = HttpRequest::new(body);
        assert_eq!(graphql_request(req, None).await.err().unwrap().status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn multipart_requires_a_user_before_polling_the_body() {
        let (parts, _) = multipart(&[1]).into_parts();
        let body = Body::from_stream(futures::stream::poll_fn(
            |_| -> std::task::Poll<Option<Result<bytes::Bytes, std::io::Error>>> {
                panic!("unauthenticated multipart body was polled")
            },
        ));
        let req = HttpRequest::from_parts(parts, body);
        assert_eq!(graphql_request(req, None).await.err().unwrap().status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn multipart_enforces_role_specific_file_limits() {
        for (user, limit) in [(user(false), ARTWORK_MAX), (user(true), ADMIN_FILE_LIMIT)] {
            assert_eq!(
                graphql_request(multipart(&[limit + 1]), Some(&user)).await.err().unwrap().status(),
                StatusCode::PAYLOAD_TOO_LARGE
            );

            let req = graphql_request(multipart(&[limit]), Some(&user)).await.unwrap();
            assert_eq!(req.uploads.len(), 1);
            assert_eq!(req.uploads[0].content.len(), limit);
        }
    }

    #[tokio::test]
    async fn multipart_rejects_multiple_files() {
        let req = graphql_request(multipart(&[1, 1]), Some(&user(false))).await;
        assert_eq!(req.err().unwrap().status(), StatusCode::BAD_REQUEST);
    }

    #[tokio::test]
    async fn json_reset_requests_still_parse() {
        let req = HttpRequest::builder()
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"query":"mutation($image:Upload){upload(image:$image)}","variables":{"image":null}}"#))
            .unwrap();

        assert!(graphql_request(req, None).await.unwrap().uploads.is_empty());
    }
}
