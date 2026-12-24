//! HTTP content coding for direct uploads only.

use std::io::Read;

use axum::{
    body::{Body, to_bytes},
    http::{
        HeaderMap, HeaderValue, StatusCode,
        header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_LENGTH, VARY},
    },
    response::{IntoResponse, Response},
};
use bytes::Bytes;
use flate2::{Compression, bufread::MultiGzDecoder, read::GzEncoder};

use crate::{error::ApiError, routes::MAX_UPLOAD_BYTES};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Encoding {
    Identity,
    Gzip,
    Brotli,
}

impl Encoding {
    pub(super) fn from_headers(headers: &HeaderMap) -> Result<Self, ApiError> {
        let mut values = headers.get_all(CONTENT_ENCODING).iter();
        let Some(value) = values.next() else {
            return Ok(Self::Identity);
        };
        if values.next().is_some() {
            return Err(ApiError::bad_request("multiple content encodings"));
        }
        match value.to_str() {
            Ok(value) if value.eq_ignore_ascii_case("identity") => Ok(Self::Identity),
            Ok(value) if value.eq_ignore_ascii_case("gzip") => Ok(Self::Gzip),
            Ok(value) if value.eq_ignore_ascii_case("br") => Ok(Self::Brotli),
            _ => Err(ApiError::bad_request(
                "unsupported content encoding (use identity, gzip, or br)",
            )),
        }
    }

    pub(super) async fn decode(self, bytes: Bytes) -> Result<Bytes, ApiError> {
        if self == Self::Identity {
            return Ok(bytes);
        }
        tokio::task::spawn_blocking(move || match self {
            Self::Gzip => read_decompressed(MultiGzDecoder::new(bytes.as_ref())),
            Self::Brotli => {
                // Reject the Large Window Brotli marker (RFC 9841, section 6).
                if bytes.first() == Some(&0x11) {
                    return Err(ApiError::bad_request("unsupported Brotli window format"));
                }
                let mut decoder = brotli::Decompressor::new(bytes.as_ref(), 4096);
                let decoded = read_decompressed(&mut decoder)?;
                // Check both unread input and bytes buffered beyond EOF.
                if !decoder.get_ref().is_empty() || !matches!(decoder.read(&mut [0]), Ok(0)) {
                    return Err(ApiError::bad_request("invalid compressed mail"));
                }
                Ok(decoded)
            }
            Self::Identity => Ok(bytes),
        })
        .await
        .map_err(|error| ApiError::internal(error.to_string()))?
    }
}

fn read_decompressed(decoder: impl Read) -> Result<Bytes, ApiError> {
    let mut decoded = Vec::new();
    // Read one extra byte to distinguish exact-size input from overflow.
    decoder
        .take(MAX_UPLOAD_BYTES as u64 + 1)
        .read_to_end(&mut decoded)
        .map_err(|_error| ApiError::bad_request("invalid compressed mail"))?;
    if decoded.len() > MAX_UPLOAD_BYTES {
        return Err(ApiError::PayloadTooLarge);
    }
    Ok(Bytes::from(decoded))
}

/// RFC 9110 qvalues have at most three fractional digits. Use integer thousandths.
fn quality(value: &str) -> Option<u16> {
    let (whole, fraction) = value.split_once('.').unwrap_or((value, ""));
    if fraction.len() > 3 || !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match whole {
        "1" if fraction.bytes().all(|b| b == b'0') => Some(1000),
        "0" => Some(
            fraction
                .bytes()
                .zip([100, 10, 1])
                .map(|(b, weight)| u16::from(b - b'0') * weight)
                .sum(),
        ),
        _ => None,
    }
}

/// Explicit preferences override '*'. Implicit identity is a fallback unless
/// explicitly excluded by identity;q=0 or a wildcard with zero weight.
pub(super) fn negotiate(headers: &HeaderMap) -> Option<Encoding> {
    let (mut gzip, mut br, mut identity, mut wildcard) = (None, None, None, None);
    for line in headers.get_all(ACCEPT_ENCODING) {
        for item in line.to_str().unwrap_or_default().split(',') {
            let (name, weight) = match item.split_once(';') {
                Some((name, parameter)) => {
                    let weight = parameter
                        .split_once('=')
                        .filter(|(key, _)| key.trim().eq_ignore_ascii_case("q"))
                        .and_then(|(_, value)| quality(value.trim()))
                        .unwrap_or(0);
                    (name.trim(), weight)
                }
                None => (item.trim(), 1000),
            };
            if name.eq_ignore_ascii_case("gzip") {
                gzip = Some(weight);
            } else if name.eq_ignore_ascii_case("br") {
                br = Some(weight);
            } else if name.eq_ignore_ascii_case("identity") {
                identity = Some(weight);
            } else if name == "*" {
                wildcard = Some(weight);
            }
        }
    }
    let preferred = [
        (identity.unwrap_or(0), Encoding::Identity),
        (gzip.or(wildcard).unwrap_or(0), Encoding::Gzip),
        (br.or(wildcard).unwrap_or(0), Encoding::Brotli),
    ]
    .into_iter()
    .filter(|(q, _)| *q > 0)
    .max_by_key(|(q, _)| *q);
    preferred
        .map(|(_, coding)| coding)
        .or_else(|| (identity.is_none() && wildcard != Some(0)).then_some(Encoding::Identity))
}

/// Select a representation before polling the handler so a 406 never writes.
pub(super) async fn respond(
    encoding: Option<Encoding>,
    handler: impl Future<Output = Result<Response, ApiError>>,
) -> Response {
    let mut response = match encoding {
        None => StatusCode::NOT_ACCEPTABLE.into_response(),
        Some(Encoding::Identity) => handler.await.into_response(),
        Some(coding) => compress(coding, handler.await.into_response())
            .await
            .unwrap_or_else(|| StatusCode::INTERNAL_SERVER_ERROR.into_response()),
    };
    response.headers_mut().append(VARY, HeaderValue::from_static("Accept-Encoding"));
    response
}

async fn compress(coding: Encoding, response: Response) -> Option<Response> {
    let (mut parts, body) = response.into_parts();
    let bytes = to_bytes(body, MAX_UPLOAD_BYTES).await.ok()?;
    let (name, encoded) = tokio::task::spawn_blocking(move || {
        let mut output = Vec::new();
        let name = match coding {
            Encoding::Gzip => {
                GzEncoder::new(bytes.as_ref(), Compression::fast())
                    .read_to_end(&mut output)
                    .ok()?;
                "gzip"
            }
            Encoding::Brotli => {
                brotli::CompressorReader::new(bytes.as_ref(), 4096, 3, 20)
                    .read_to_end(&mut output)
                    .ok()?;
                "br"
            }
            Encoding::Identity => return None,
        };
        Some((name, output))
    })
    .await
    .ok()??;
    parts.headers.remove(CONTENT_LENGTH);
    parts.headers.insert(CONTENT_ENCODING, HeaderValue::from_static(name));
    Some(Response::from_parts(parts, Body::from(encoded)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn honors_quality_wildcard_exclusions_and_repeated_accept_headers() {
        use Encoding::{Brotli, Gzip, Identity};
        for (values, expected) in [
            (vec![], Some(Identity)),
            (vec![""], Some(Identity)),
            (vec!["zstd"], Some(Identity)),
            (vec!["gzip;q=0, br;q=0"], Some(Identity)),
            (vec!["gzip;q=0.75", "BR;Q=0.749"], Some(Gzip)),
            (vec!["identity;q=1, gzip;q=0.9"], Some(Identity)),
            (vec!["gzip;q=0.001, br;q=0.002"], Some(Brotli)),
            (vec!["gzip;q=1.1, br;q=0.0001"], Some(Identity)),
            (vec!["*;q=0.5, br;q=0"], Some(Gzip)),
            (vec!["*;q=0, br;q=0.1"], Some(Brotli)),
            (vec!["*;q=0, identity;q=0.5"], Some(Identity)),
            (vec!["*;q=0"], None),
            (vec!["identity;q=0, br;q=0, gzip;q=0"], None),
        ] {
            let mut headers = HeaderMap::new();
            for value in &values {
                headers.append(ACCEPT_ENCODING, HeaderValue::from_static(value));
            }
            assert_eq!(negotiate(&headers), expected, "{values:?}");
        }
    }
}
