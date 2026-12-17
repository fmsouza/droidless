// lanekeep/rules/console-confined.rule.ts
import { defineRule } from 'lanekeep';

const inCrate = (file: string, crate: string): boolean => new RegExp(`(^|/)crates/${crate}/`).test(file);

/** Console hosts and DevTools method names: only the two Console crates may spell them. */
const CONSOLE_STRINGS = [
  'clients6.google.com',
  'play.google.com/console',
  'Runtime.evaluate',
  'Input.dispatchMouseEvent',
  'Target.attachToTarget',
];
/** The Console host alone may also appear in checklist links: these files and every `*_test.rs`. */
const CHECKLIST_HOST = 'play.google.com/console';
const CHECKLIST_FILES = /(^|\/)crates\/droidless-(store\/src\/web|cloud\/src\/checklist)\.rs$|_test\.rs$/;
/** Never in any string, in any crate. */
const FORBIDDEN_RE = /leafblower|botguard/i;
/** Selectors that find an element by its text break when Google rewords a page. */
const TEXT_SELECTORS = [':contains(', 'innerText =='];

export default defineRule({
  id: 'droidless/console-confined',
  language: ['rust'],
  severity: 'error',
  card: {
    message:
      'Console hosts and DevTools methods live in droidless-browser and droidless-console; no string names BotGuard or leafblower; droidless-console selects no element by its text',
    remediation:
      'Move the code into crates/droidless-browser (the DevTools pipe) or crates/droidless-console (the Console), or drop the string. `play.google.com/console` alone may stay in a checklist link (crates/droidless-store/src/web.rs, crates/droidless-cloud/src/checklist.rs, any `*_test.rs`). Never write `leafblower` or `botguard` in a string. In droidless-console select by role, attribute or structure, never `:contains(` or `innerText ==`.',
    examples: {
      bad: 'let m = "Runtime.evaluate"; // in droidless-play',
      good: 'let m = "Runtime.evaluate"; // in droidless-browser',
    },
  },
  gates: { pathMatches: ['**/*.rs'] },
  query: `[(string_literal) @s (raw_string_literal) @s]`,
  check(ctx, m) {
    if (m.s === undefined) return;
    const text = ctx.text(m.s) ?? '';
    const file = ctx.filePath;
    const flag = (what: string, why: string) => ctx.report(m.s!, { message: `\`${what}\` ${why} (${file})` });

    const forbidden = FORBIDDEN_RE.exec(text);
    if (forbidden !== null) flag(forbidden[0].toLowerCase(), 'must not appear in any string');

    if (inCrate(file, 'droidless-console')) {
      for (const sel of TEXT_SELECTORS) {
        if (text.includes(sel)) flag(sel, 'selects an element by its text; select by role, attribute or structure');
      }
    }

    if (inCrate(file, 'droidless-browser') || inCrate(file, 'droidless-console')) return;
    for (const s of CONSOLE_STRINGS) {
      if (!text.includes(s)) continue;
      if (s === CHECKLIST_HOST && CHECKLIST_FILES.test(file)) continue;
      flag(s, 'may appear only in droidless-browser and droidless-console');
    }
  },
});
