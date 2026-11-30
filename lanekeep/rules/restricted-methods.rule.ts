// lanekeep/rules/restricted-methods.rule.ts
import { defineRule } from 'lanekeep';
import type { Node, RuleContext } from 'lanekeep';
import { appliesTo } from 'lanekeep/patterns';
import { stripLiterals } from './lib/rust.ts';

/** One forbidden method, whatever type it is called on. */
export interface MethodRestriction {
  /** The method name as it is written after the dot, e.g. `elapsed`. */
  method: string;
  /** Where the restriction applies, with `!` carve-outs. Omitted means everywhere. */
  from?: string[];
  /** What to do instead. Carried into the message. */
  reason?: string;
}

export interface RestrictedMethodsOptions {
  restrictions?: MethodRestriction[];
}

export default (options: RestrictedMethodsOptions = {}) => {
  const restrictions = options.restrictions ?? [];
  const report = (ctx: RuleContext, node: Node, name: string): void => {
    for (const r of restrictions) {
      if (r.method !== name) continue;
      if (!appliesTo(r.from, ctx.filePath)) continue;
      const reason = r.reason ?? 'this method is not allowed here';
      ctx.report(node, { message: `calling '.${name}()' is restricted — ${reason}` });
      return;
    }
  };
  return defineRule({
    id: 'droidless/restricted-methods',
    language: ['rust'],
    severity: 'error',
    card: {
      message: 'a method that reads the real clock or waits on its own is called only through its seam',
      remediation:
        '`lanekeep/no-restricted-calls` matches paths, and a method call carries no path (`started.elapsed()`), so it cannot tell `Instant::elapsed` from any other method. This rule matches the method name. Take the reading from a `Clock` and subtract, or wait through a `Sleeper`; or move the code into the file that is allowed to make the call.',
      examples: {
        bad: 'fn age(t: std::time::SystemTime) -> Option<Duration> { t.elapsed().ok() }',
        good: 'fn age(c: &dyn Clock, t: Duration) -> Duration { c.monotonic() - t }',
      },
    },
    gates: { pathMatches: ['**/*.rs'], fileContains: ['.'] },
    // A macro's arguments are only tokens to the parser, so they are scanned as text.
    query: `[
      (call_expression function: (field_expression field: (field_identifier) @method)) @call
      (macro_invocation (token_tree) @args) @macro
    ]`,
    check(ctx, m) {
      if (m.method !== undefined && m.call !== undefined) {
        report(ctx, m.method, ctx.text(m.method) ?? '');
        return;
      }
      if (m.args === undefined || m.macro === undefined) return;
      const code = stripLiterals(ctx.text(m.args) ?? '');
      const call = /(?<![.])\.\s*([A-Za-z_][A-Za-z0-9_]*)\s*(?:::\s*<[^()]*>\s*)?\(/g;
      for (let c = call.exec(code); c !== null; c = call.exec(code)) report(ctx, m.macro, c[1]);
    },
  });
};
