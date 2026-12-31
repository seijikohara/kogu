//! The URLs in the fields.

use std::borrow::Cow;

use kogu_tool::Problem;
use percent_encoding::percent_decode_str;
use url::Url;

/// Reads the URL in the field `url`. `schemes` contains the scheme with encryption and then
/// the one without it.
///
/// A URL without a scheme gets the first one. A server on the same Mac gets the second one,
/// because it seldom has a certificate.
///
/// # Errors
///
/// Returns a problem for a wrong URL and for another scheme.
pub fn read(text: &str, schemes: [&str; 2]) -> Result<Url, Problem> {
    let [secure, open] = schemes;
    let text = text.trim();
    let text = if text.contains("://") {
        Cow::Borrowed(text)
    } else {
        let scheme = if is_on_this_mac(text) { open } else { secure };
        Cow::Owned(format!("{scheme}://{text}"))
    };
    let url = Url::parse(&text).map_err(|error| {
        Problem::new(format!("Kogu cannot read the URL: {error}."))
            .hint(format!("Type a URL such as {secure}://api.example.com/."))
            .in_field("url")
    })?;
    let scheme = url.scheme();
    if !schemes.contains(&scheme) {
        return Err(
            Problem::new(format!("The tool cannot use the scheme {scheme}://."))
                .hint(format!("Use a URL with {open}:// or {secure}://."))
                .in_field("url"),
        );
    }
    Ok(url)
}

fn is_on_this_mac(text: &str) -> bool {
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|host| {
        text.strip_prefix(host)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with([':', '/', '?']))
    })
}

/// Removes the name and the password from a URL, and returns both.
pub fn take_user(url: &mut Url) -> Option<(String, String)> {
    if url.username().is_empty() && url.password().is_none() {
        return None;
    }
    let decode = |text| percent_decode_str(text).decode_utf8_lossy().into_owned();
    let user = decode(url.username());
    let password = decode(url.password().unwrap_or_default());
    // Both functions fail only for a URL without a host.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    Some((user, password))
}
