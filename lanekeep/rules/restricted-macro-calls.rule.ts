// lanekeep/rules/restricted-macro-calls.rule.ts
import { defineRule } from 'lanekeep';
import { appliesTo, matches } from 'lanekeep/patterns';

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

/** Every path written as a call inside a macro's arguments: `writeln!(std::io::stdout(), "{}",
 * f(x))` gives `std::io::stdout` and `f`. String and char literals and comments are dropped first,
 * so a call spelled inside a message is not one. */
export function calledPaths(tokens: string): string[] {
  const code = tokens
    .replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g, ' ')
    .replace(/r(#*)"[\s\S]*?"\1/g, '""')
    .replace(/b?"(?:\\[\s\S]|[^"\\])*"/g, '""')
    .replace(/b?'(?:\\.|[^'\\])'/g, "''");
  const out: string[] = [];
  const call = /((?:[A-Za-z_][A-Za-z0-9_]*\s*::\s*)*[A-Za-z_][A-Za-z0-9_]*)\s*(?:::\s*<[^()]*>\s*)?\(/g;
  for (let m = call.exec(code); m !== null; m = call.exec(code)) {
    const before = code.slice(0, m.index).trimEnd();
    // `.name(` is a method call and `::name(` a tail already counted from its start.
    if (before.endsWith('.') || before.endsWith('::')) continue;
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
