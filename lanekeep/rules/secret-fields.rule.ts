// lanekeep/rules/secret-fields.rule.ts
import { defineRule } from 'lanekeep';

const SECRET_NAME_RE = /(?:^|_)(?:secret|password|passphrase|token|master_key|secret_key|private_key)(?:$|_)/;
/** Field names that look secret but are not (Google API paging tokens are public). */
const PUBLIC_NAMES = new Set(['page_token', 'next_page_token']);

export default defineRule({
  id: 'droidless/secret-fields',
  language: ['rust'],
  severity: 'error',
  card: {
    message: 'A field that holds a secret has type `droidless_core::Secret`, so it is redacted and zeroized',
    remediation:
      'Change the field type to `droidless_core::Secret` (or `Option<Secret>`). `Secret` prints as `<redacted>` in `Debug` and `Display`, cannot be serialised, and wipes its bytes on drop; a `String` or `Vec<u8>` does none of that and leaks through `Debug`, logs, `--json` output and error messages.',
    examples: {
      bad: 'struct Keystore { store_password: String }',
      good: 'struct Keystore { store_password: Secret }',
    },
  },
  gates: { pathMatches: ['**/*.rs'] },
  query: `(field_declaration name: (field_identifier) @name type: (_) @ty) @field`,
  check(ctx, m) {
    if (m.name === undefined || m.ty === undefined || m.field === undefined) return;
    const name = ctx.text(m.name) ?? '';
    if (PUBLIC_NAMES.has(name) || !SECRET_NAME_RE.test(name)) return;
    const ty = (ctx.text(m.ty) ?? '').replace(/\s+/g, '');
    if (/^(?:Option<)?(?:&(?:'\w+)?)?(?:crate::|droidless_core::)?(?:secret::)?Secret>?$/.test(ty)) return;
    ctx.report(m.field, { message: `field \`${name}: ${ty}\` holds a secret but is not \`droidless_core::Secret\`` });
  },
});
