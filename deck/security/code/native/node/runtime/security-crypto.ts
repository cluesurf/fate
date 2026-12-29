// Minimal optional DOMPurify pre-sanitizer wrapper for `@fate/security`.
// Canonical HTML allowlist sanitization runs in pure Fate (`deck/security/code/sanitize.fate`).

const securityCrypto = (() => {
  type SanitizeFunction = (html: string, options?: Record<string, unknown>) => string;
  let cached: SanitizeFunction | null | undefined;

  return {
    preSanitizeHtml: (html: string, allowedTags: readonly string[]): string => {
      if (cached === undefined) {
        cached = null;
        try {
          const moduleApi = process.getBuiltinModule("node:module") as {
            createRequire: (url: string) => (identifier: string) => unknown;
          };
          const loaded = moduleApi.createRequire(import.meta.url)("isomorphic-dompurify") as {
            sanitize?: SanitizeFunction;
          };
          if (loaded && typeof loaded.sanitize === "function") {
            cached = loaded.sanitize.bind(loaded);
          }
        } catch {
          cached = null;
        }
      }
      return cached
        ? cached(html, { ALLOWED_TAGS: [...allowedTags], ALLOWED_ATTR: ["href", "title"] })
        : html;
    },
  };
})();
