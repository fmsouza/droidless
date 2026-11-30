// lanekeep/rules/restricted-methods.rule.ts
import { defineRule } from 'lanekeep';
import { appliesTo } from 'lanekeep/patterns';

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
    query: `(call_expression function: (field_expression field: (field_identifier) @method)) @call`,
    check(ctx, m) {
      if (m.method === undefined || m.call === undefined) return;
      const name = ctx.text(m.method) ?? '';
      for (const r of restrictions) {
        if (r.method !== name) continue;
        if (!appliesTo(r.from, ctx.filePath)) continue;
        const reason = r.reason ?? 'this method is not allowed here';
        ctx.report(m.method, { message: `calling '.${name}()' is restricted — ${reason}` });
        break;
      }
    },
  });
};
