// Minimal optional browser DOMPurify pre-sanitizer wrapper for `@fate/security`.
// Canonical HTML allowlist sanitization runs in pure Fate (`deck/security/code/sanitize.fate`).

const securityCrypto = (() => ({
  preSanitizeHtml: (html: string, allowedTags: readonly string[]): string => {
    const purifier = (globalThis as Record<string, unknown>).DOMPurify as
      | { sanitize?: (input: string, options?: Record<string, unknown>) => string }
      | undefined;
    if (purifier && typeof purifier.sanitize === "function") {
      return purifier.sanitize(html, { ALLOWED_TAGS: [...allowedTags], ALLOWED_ATTR: ["href", "title"] });
    }
    return html;
  },
}))();
