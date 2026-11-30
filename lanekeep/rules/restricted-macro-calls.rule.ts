// lanekeep/rules/restricted-macro-calls.rule.ts
import { defineRule } from 'lanekeep';
import { appliesTo, matches } from 'lanekeep/patterns';
import { stripLiterals } from './lib/rust.ts';

/** One forbidden call, in the same shape as a `lanekeep/no-restricted-calls` restriction, so the
 * two lists can be kept identical. */
export interface MacroCallRestriction {
  /** The call as it is written, with `*` globs, e.g. `*io::stdout`. */
  call: string;
  /** Where the restriction applies, with `!` carve-outs. Omitted means everywhere. */
  from?: string[];
  /** What to do instead. Carried into the message. */
  reason?: string;
}

export interface RestrictedMacroCallsOptions {
  restrictions?: MacroCallRestriction[];
}

/** Every path written inside a macro's arguments, called or not: `writeln!(std::io::stdout(), "{}",
 * f(x))` gives `std::io::stdout` and `f`, and `run!(std::time::SystemTime::now)` or
 * `m!((std::thread::sleep)(d))` give the restricted path too. String and char literals and
 * comments are dropped first, so a path spelled inside a message is not one, a path in value position
 * whose last segment starts with a capital is a type or a variant and is left out, and a raw identifier
 * (`std::r#env::var`, `r#std::env::var`) is read as the name it spells. */
export function calledPaths(tokens: string): string[] {
  const code = stripLiterals(tokens);
  const out: string[] = [];
  const path = /(?:::\s*)?((?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*[A-Za-z_][A-Za-z0-9_]*)/g;
  for (let m = path.exec(code); m !== null; m = path.exec(code)) {
    // `.name` is a field or a method, and a number's suffix (`1u8`) is not a path.
    const before = code.slice(0, m.index).trimEnd();
    if (/(?:^|[^.])\.$/.test(before) || /[0-9]$/.test(code.slice(0, m.index))) continue;
    // A path that is not called and ends in a capital names a type or a variant
    // (`std::env::VarError::NotPresent`), not a function.
    const called = /^\s*\(/.test(code.slice(m.index + m[0].length));
    const last = m[1].split('::').pop()?.trim() ?? '';
    if (!called && /^[A-Z]/.test(last)) continue;
    out.push(m[1].replace(/\s+/g, ''));
  }
  return out;
}

export default (options: RestrictedMacroCallsOptions = {}) => {
  const restrictions = options.restrictions ?? [];
  return defineRule({
    id: 'droidless/restricted-macro-calls',
    language: ['rust'],
    severity: 'error',
    card: {
      message: 'a restricted call cannot hide inside a macro',
      remediation:
        '`lanekeep/no-restricted-calls` reads the syntax tree, and a macro\'s arguments are only tokens there, so `writeln!(std::io::stdout(), ..)` would slip past it. Go through the seam the message names (take a writer, a `Clock`, an `Env`), or move the code into the file that is allowed to make the call.',
      examples: {
        bad: 'fn done() { let _ = writeln!(std::io::stdout(), "done"); }',
        good: 'fn done(out: &mut dyn Write) { let _ = writeln!(out, "done"); }',
      },
    },
    gates: { pathMatches: ['**/*.rs'], fileContains: ['!'] },
    query: `(macro_invocation (token_tree) @args) @macro`,
    check(ctx, m) {
      if (m.args === undefined || m.macro === undefined) return;
      for (const path of calledPaths(ctx.text(m.args) ?? '')) {
        for (const r of restrictions) {
          if (!matches(r.call, path)) continue;
          if (!appliesTo(r.from, ctx.filePath)) continue;
          const reason = r.reason ?? 'this call is not allowed here';
          ctx.report(m.macro, { message: `calling '${path}' inside a macro is restricted — ${reason}` });
          break;
        }
      }
    },
  });
};
