// lanekeep/rules/secret-fields.rule.ts
import { defineRule } from 'lanekeep';

/** A name holds a secret when it ENDS, after the start or an underscore, in one of these words
 * (plural allowed): `refresh_token` and `cookies` do, `token_uri`, `private_key_id` and
 * `keystore_path` only mention one. `secret_key` is listed as well, as it ends in `key`. */
const SECRET_NAME_RE =
  /(?:^|_)(?:secret|secret_key|password|passphrase|token|cookie|data_key|api_key|private_key|keystore|credential|private_key_pem|signing_key|apikey|assertion|key_data)s?$/;
/** Field names that look secret but are not (Google API paging tokens are public). */
const PUBLIC_NAMES = new Set(['page_token', 'next_page_token', 'previous_page_token']);
/** The one file that defines `Secret` and so names a tuple struct after it. */
const SECRET_FILE = 'crates/droidless-core/src/secret.rs';

const SECRET_TYPE_RE = /^(?:crate::|droidless_core::)?(?:secret::)?Secret$/;
/** Types that cannot hold a secret, whatever the field is called: `max_tokens: u32`,
 * `has_password: bool`, `keystore: PathBuf`. The type is already tidied. */
const PLAIN_TYPE_RE =
  /^(?:std::(?:time|path)::|core::time::)?(?:bool|[iu](?:8|16|32|64|128|size)|f(?:32|64)|Duration|Path|PathBuf)$/;
const WRAPPER_RE = /^(?:std::(?:sync|boxed)::)?(?:Option|Vec|Mutex|RwLock|OnceLock|Arc|Box)<(.*)>$/;

/** Whitespace as one space, and none around punctuation: `& 'a  Secret` is `&'a Secret`. */
export const tidyType = (ty: string): string => ty.replace(/\s+/g, ' ').replace(/\s*([<>:,&])\s*/g, '$1').trim();

/** `Secret`, or `Option`, `Vec`, `Mutex`, `RwLock`, `OnceLock`, `Arc` or `Box` around one, behind
 * any number of references. The type is already tidied. */
export function isSecretType(ty: string): boolean {
  const bare = ty.replace(/^(?:&(?:'\w+ )?(?:mut )?)+/, '');
  if (SECRET_TYPE_RE.test(bare)) return true;
  // `[Secret]` (behind a reference), `[Secret; N]`, and maps whose values are secrets.
  const seq = /^\[(.*?)(?:;[^\]]*)?\]$/.exec(bare);
  if (seq !== null) return isSecretType(seq[1]);
  const map = /^(?:std::collections::)?(?:HashMap|BTreeMap)<[^,]*(?:<[^>]*>)?[^,]*,(.*)>$/.exec(bare);
  if (map !== null) return isSecretType(map[1]);
  const inner = WRAPPER_RE.exec(bare);
  return inner !== null && isSecretType(inner[1]);
}

/** `RefreshToken` is `refresh_token`, and a run of capitals is one word: `APIKey` is `api_key`. */
const snakeCase = (name: string): string =>
  name.replace(/([A-Z]+)([A-Z][a-z])/g, '$1_$2').replace(/([a-z0-9])([A-Z])/g, '$1_$2').toLowerCase();

/** `Duration`, a number, `bool` or a path holds nothing secret, behind any references or an `Option`. */
const isPlainType = (ty: string): boolean => {
  const bare = ty.replace(/^(?:&(?:'\w+ )?(?:mut )?)+/, '');
  if (PLAIN_TYPE_RE.test(bare)) return true;
  const option = /^(?:std::option::)?Option<(.*)>$/.exec(bare);
  return option !== null && isPlainType(option[1]);
};

const holdsSecret = (name: string): boolean => !PUBLIC_NAMES.has(name) && SECRET_NAME_RE.test(name);

export default defineRule({
  id: 'droidless/secret-fields',
  language: ['rust'],
  severity: 'error',
  card: {
    message: 'A field that holds a secret has type `droidless_core::Secret`, so it is redacted and zeroized',
    remediation:
      'Change the field type to `droidless_core::Secret` (or `Option<Secret>`, `Vec<Secret>`, `&[Secret]`, `[Secret; N]`, a `HashMap` or `BTreeMap` with `Secret` values, or a `Mutex`, `RwLock`, `OnceLock`, `Arc` or `Box` around one). `Secret` prints as `<redacted>` in `Debug` and `Display`, cannot be serialised, and wipes its bytes on drop; a `String` or `Vec<u8>` does none of that and leaks through `Debug`, logs, `--json` output and error messages. A name holds a secret when it ends in secret, password, passphrase, token, cookie, data_key, api_key, private_key, private_key_pem, signing_key, apikey, assertion, key_data, keystore or credential (plural allowed); a field of type bool, a number, Duration, Path or PathBuf is never checked; a tuple struct or tuple variant named like that must wrap one too.',
    examples: {
      bad: 'struct Keystore { store_password: String }',
      good: 'struct Keystore { store_password: Secret }',
    },
  },
  gates: { pathMatches: ['**/*.rs'] },
  query: `[
    (field_declaration name: (field_identifier) @name type: (_) @ty) @field
    (struct_item name: (type_identifier) @tname body: (ordered_field_declaration_list) @tuple) @item
    (enum_variant name: (identifier) @tname body: (ordered_field_declaration_list) @tuple) @item
  ]`,
  check(ctx, m) {
    if (m.name !== undefined && m.ty !== undefined && m.field !== undefined) {
      const name = ctx.text(m.name) ?? '';
      if (!holdsSecret(name)) return;
      const ty = tidyType(ctx.text(m.ty) ?? '');
      if (isSecretType(ty) || isPlainType(ty)) return;
      ctx.report(m.field, { message: `field \`${name}: ${ty}\` holds a secret but is not \`droidless_core::Secret\`` });
      return;
    }
    if (m.tname === undefined || m.tuple === undefined || m.item === undefined) return;
    if (ctx.filePath.endsWith(SECRET_FILE)) return;
    const name = ctx.text(m.tname) ?? '';
    if (!holdsSecret(snakeCase(name))) return;
    const types = ctx
      .namedChildren(m.tuple)
      .filter((c) => !['visibility_modifier', 'attribute_item', 'line_comment', 'block_comment'].includes(ctx.kind(c)))
      .map((c) => tidyType(ctx.text(c) ?? ''));
    const bad = types.filter((t) => !isSecretType(t));
    if (bad.length === 0) return;
    ctx.report(m.item, { message: `\`${name}(${bad.join(', ')})\` holds a secret but does not wrap \`droidless_core::Secret\`` });
  },
});
