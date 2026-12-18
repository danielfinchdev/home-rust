use std::net::Ipv6Addr;

use url::Url;

use crate::{CLIENT_ID, Error, REDIRECT_URI};

const DEFAULT_PORT: u16 = 8123;

/// Turns what a user types into the base URL of a Home Assistant server.
///
/// Without a scheme it is `http` on port 8123, except for Nabu Casa remote
/// addresses, which only exist as `https`. With a scheme the port is kept.
pub fn normalize_url(input: &str) -> Result<Url, Error> {
    let input = input.trim();
    let bare = !input.contains("://");
    let text = if !bare {
        input.to_owned()
    } else if input.parse::<Ipv6Addr>().is_ok() {
        format!("http://[{input}]")
    } else {
        format!("http://{input}")
    };
    let authority = text
        .split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '\\', '?', '#']).next())
        .unwrap_or_default();
    if authority.is_empty() || authority.contains('@') {
        return Err(Error::InvalidUrl);
    }
    let has_port = authority
        .rsplit(']')
        .next()
        .is_some_and(|tail| tail.contains(':'));

    let mut url = Url::parse(&text).map_err(|_| Error::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(Error::InvalidUrl);
    }
    let host = url.host_str().ok_or(Error::InvalidUrl)?;
    if bare && !has_port {
        if host.ends_with(".ui.nabu.casa") {
            url.set_scheme("https").map_err(|()| Error::InvalidUrl)?;
        } else {
            url.set_port(Some(DEFAULT_PORT))
                .map_err(|()| Error::InvalidUrl)?;
        }
    }
    Ok(endpoint(&url, "/"))
}

pub fn authorize_url(base: &Url, state: &str) -> Url {
    let mut url = endpoint(base, "/auth/authorize");
    url.query_pairs_mut()
        .append_pair("response_type", "code")
        .append_pair("client_id", CLIENT_ID)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("state", state);
    url
}

/// `None` if `url` is not the OAuth callback.
pub fn parse_callback(url: &Url, expected_state: &str) -> Option<Result<String, Error>> {
    let mut target = url.clone();
    target.set_query(None);
    target.set_fragment(None);
    if target.as_str() != REDIRECT_URI {
        return None;
    }
    let param = |name: &str| {
        url.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    };
    if expected_state.is_empty() || param("state").as_deref() != Some(expected_state) {
        return Some(Err(Error::Auth));
    }
    Some(match param("code") {
        Some(code) if !code.is_empty() => Ok(code.into_owned()),
        _ => Err(Error::Auth),
    })
}

pub(crate) fn endpoint(base: &Url, path: &str) -> Url {
    let mut url = base.clone();
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_addresses() {
        for (input, expected) in [
            ("homeassistant.local", "http://homeassistant.local:8123/"),
            (" 10.0.0.5 ", "http://10.0.0.5:8123/"),
            ("host:8123", "http://host:8123/"),
            ("host:80", "http://host/"),
            ("host/lovelace/0?x=1#y", "http://host:8123/"),
            ("https://ha.example.com", "https://ha.example.com/"),
            ("HTTPS://HA.example.com/", "https://ha.example.com/"),
            (
                "https://ha.example.com:8443/a/b?c#d",
                "https://ha.example.com:8443/",
            ),
            ("http://ha.example.com", "http://ha.example.com/"),
            ("abc.ui.nabu.casa", "https://abc.ui.nabu.casa/"),
            ("[fd00::1]", "http://[fd00::1]:8123/"),
            ("fd00::1", "http://[fd00::1]:8123/"),
            ("[fd00::1]:9000", "http://[fd00::1]:9000/"),
        ] {
            assert_eq!(normalize_url(input).unwrap().as_str(), expected, "{input}");
        }
    }

    #[test]
    fn rejects_bad_addresses() {
        for input in [
            "",
            "  ",
            "http://",
            "ftp://host",
            "file:///c:/x",
            "javascript:alert(1)",
            "http://user:pass@host",
            "user@host",
            "http://@host",
            "host:99999",
            "a b",
        ] {
            assert_eq!(normalize_url(input), Err(Error::InvalidUrl), "{input}");
        }
    }

    #[test]
    fn builds_authorize_url() {
        let url = authorize_url(&Url::parse("https://ha.test/").unwrap(), "a&b");
        assert_eq!(
            url.as_str(),
            "https://ha.test/auth/authorize?response_type=code\
             &client_id=http%3A%2F%2Fhome-rust.localhost%2F\
             &redirect_uri=http%3A%2F%2Fhome-rust.localhost%2Fcallback&state=a%26b"
        );
    }

    #[test]
    fn parses_callbacks() {
        let parse = |url: &str| parse_callback(&Url::parse(url).unwrap(), "st");
        assert_eq!(
            parse("http://home-rust.localhost/callback?code=a%2Bb&state=st"),
            Some(Ok("a+b".into()))
        );
        for bad in [
            "?code=abc&state=other",
            "?code=abc",
            "?state=st",
            "?code=&state=st",
            "",
        ] {
            let url = format!("http://home-rust.localhost/callback{bad}");
            assert_eq!(parse(&url), Some(Err(Error::Auth)), "{bad}");
        }
        for other in [
            "https://home-rust.localhost/callback?code=a&state=st",
            "http://home-rust.localhost:81/callback?code=a&state=st",
            "http://home-rust.localhost/callback/x?code=a&state=st",
            "http://evil.test/callback?code=a&state=st",
            "http://user@home-rust.localhost/callback?code=a&state=st",
        ] {
            assert_eq!(parse(other), None, "{other}");
        }
    }
}
