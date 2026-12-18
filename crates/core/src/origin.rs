//! Shared by the desktop client and isolated SSO helper.
pub fn canonical_host(raw: &str) -> Result<String, &'static str> {
    const INVALID: &str =
        "Enter a valid HTTPS tenant hostname without a path, port or credentials.";
    let raw = raw.trim().to_ascii_lowercase();
    let name = raw.strip_prefix("https://").unwrap_or(&raw);
    let name = name.strip_suffix('/').unwrap_or(name);
    if !name.contains('.')
        || name.len() > 253
        || name.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
    {
        return Err(INVALID);
    }
    let url = url::Url::parse(&format!("https://{name}")).map_err(|_| INVALID)?;
    url.domain().map(str::to_owned).ok_or(INVALID)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_accept_https_dns_origins() {
        assert_eq!(
            canonical_host("https://LECTURES.Example.edu/").unwrap(),
            "lectures.example.edu"
        );
        for bad in [
            "",
            "http://host.test",
            "user@evil.test",
            "good.test?x",
            "bad.test#anchor",
            "test.edu:8443",
            "good.test/..",
            "example.org\\foo",
            "a..b",
            "127.0.0.1",
            "a%2eb.test",
            "https://@example.test",
        ] {
            assert!(canonical_host(bad).is_err(), "{bad}");
        }
    }
}
