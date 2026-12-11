//! Local-library links intentionally carry no credentials, paths, or grants.
pub(crate) fn parse(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    if url.scheme() != "a11y"
        || url.host_str() != Some("file")
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.port().is_some()
    {
        return None;
    }
    let id = url.path().strip_prefix('/')?;
    (!id.is_empty() && id.len() <= 128 && id.bytes().all(|c| c.is_ascii_hexdigit() || c == b'-')).then(|| id.to_string())
}

pub(crate) fn create(id: &str) -> String {
    format!("a11y://file/{id}")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn links_roundtrip_without_paths_or_permissions() {
        let id = a11y_library::new_id();
        assert_eq!(parse(&create(&id)), Some(id));
        for bad in ["a11y://file/../secret", "a11y://file/not-an-id", "https://file/abc", "a11y://file/abc?library=/tmp", "a11y://user:pass@file/abc"] {
            assert!(parse(bad).is_none());
        }
    }
}
