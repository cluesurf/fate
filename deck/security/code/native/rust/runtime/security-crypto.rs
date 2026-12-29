// Minimal audited `ammonia` HTML pre-sanitizer wrapper for `@fate/security`.
// Canonical HTML allowlist sanitization runs in pure Fate (`deck/security/code/sanitize.fate`).
mod security_crypto {
    pub fn pre_sanitize_html(html: impl AsRef<str>) -> String {
        ammonia::Builder::default()
            .url_relative(ammonia::UrlRelative::Deny)
            .add_clean_content_tags(&["svg", "math", "template"])
            .clean(html.as_ref())
            .to_string()
    }
}
