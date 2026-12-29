// Minimal audited OWASP HTML pre-sanitizer wrapper for `@fate/security`.
// Canonical HTML allowlist sanitization runs in pure Fate (`deck/security/code/sanitize.fate`).
object securityCrypto {
    fun preSanitizeHtml(html: String): String =
        org.owasp.html.Sanitizers.FORMATTING
            .and(org.owasp.html.Sanitizers.LINKS)
            .and(org.owasp.html.Sanitizers.BLOCKS)
            .sanitize(html)
}
