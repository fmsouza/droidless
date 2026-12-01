// lanekeep/rules/http-confined.rule.ts
import { defineRule } from 'lanekeep';

/** The HTTP and TLS crates that only droidless-http may depend on. */
const HTTP_CRATES = new Set(['ureq', 'rustls', 'rustls-pki-types', 'webpki-roots']);

/** Tables that declare dependencies, including [target.'cfg(..)'.*] forms. */
const DEP_TABLE_RE = /^\[\s*(?:target\.[^\]]+\.)?(?:dev-|build-)?dependencies(?:\.([^\]\s]+))?\s*\]/;
const NAME_RE = /^"?([A-Za-z0-9_-]+)"?\s*(?:\.|=)/;
const PACKAGE_RE = /\bpackage\s*=\s*"([^"]+)"/;

export default defineRule({
  id: 'droidless/http-confined',
  language: ['toml'],
  severity: 'error',
  card: {
    message: 'HTTP and TLS crates are used only by droidless-http',
    remediation:
      'Remove the dependency from this crate and send requests through the Transport that droidless-http provides. Only crates/droidless-http/Cargo.toml may list ureq, rustls, rustls-pki-types or webpki-roots.',
    examples: {
      bad: '# crates/droidless-play/Cargo.toml\n[dependencies]\nureq = { workspace = true }',
      good: '# crates/droidless-http/Cargo.toml\n[dependencies]\nureq = { workspace = true }',
    },
  },
  gates: { pathMatches: ['**/crates/*/Cargo.toml'] },
  query: `(document) @root`,
  check(ctx, m) {
    if (m.root === undefined) return;
    if (/(^|\/)crates\/droidless-http\/Cargo\.toml$/.test(ctx.filePath)) return;
    const lines = (ctx.text(m.root) ?? '').split('\n');
    const seen = new Set<string>();
    const flag = (name: string, i: number) => {
      if (!HTTP_CRATES.has(name) || seen.has(name)) return;
      seen.add(name);
      ctx.report(m.root!, {
        message: `line ${i + 1}: \`${name}\` may be used only by droidless-http; send requests through its Transport`,
      });
    };
    let inDeps = false;
    lines.forEach((raw, i) => {
      const line = raw.trim();
      if (line.startsWith('[')) {
        const table = DEP_TABLE_RE.exec(line);
        inDeps = table !== null && table[1] === undefined;
        // [dependencies.foo] form: the table itself is the dependency.
        if (table !== null && table[1] !== undefined) {
          const body = lines.slice(i + 1).join('\n').split(/\n\s*\[/)[0];
          flag(PACKAGE_RE.exec(body)?.[1] ?? table[1].replace(/"/g, ''), i);
        }
        return;
      }
      if (!inDeps || line === '' || line.startsWith('#')) return;
      const name = NAME_RE.exec(line)?.[1];
      if (name === undefined) return;
      flag(PACKAGE_RE.exec(line)?.[1] ?? name, i);
    });
  },
});
