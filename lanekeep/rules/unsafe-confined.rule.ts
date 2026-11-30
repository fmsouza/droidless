// lanekeep/rules/unsafe-confined.rule.ts
import { defineRule } from 'lanekeep';
import type { Node, RuleContext } from 'lanekeep';

export interface UnsafeConfinedOptions {
  /** The only files where `unsafe` may appear. */
  allow?: string[];
}

function globToRe(glob: string): RegExp {
  const esc = glob.replace(/[.+^${}()|[\]\\]/g, '\\$&').replace(/\*\*/g, '\u0000').replace(/\*/g, '[^/]*');
  return new RegExp('^' + esc.replace(/\u0000/g, '.*') + '$');
}

function isComment(ctx: RuleContext, node: Node): boolean {
  const k = ctx.kind(node);
  return k === 'line_comment' || k === 'block_comment';
}

function previousComment(ctx: RuleContext, node: Node): string {
  // Walk up to the statement that holds the unsafe block, then read the run of comments right
  // before it: a `// SAFETY:` comment may take several lines.
  let cur: Node | undefined = node;
  for (let depth = 0; cur !== undefined && depth < 4; depth += 1) {
    const parent = ctx.parent(cur);
    if (parent === undefined) break;
    const sibs = ctx.namedChildren(parent);
    let idx = sibs.indexOf(cur);
    const run: string[] = [];
    while (idx > 0 && isComment(ctx, sibs[idx - 1])) {
      run.unshift(ctx.text(sibs[idx - 1]) ?? '');
      idx -= 1;
    }
    if (run.length > 0) return run.join('\n');
    cur = parent;
  }
  return '';
}

export default (options: UnsafeConfinedOptions = {}) => {
  const allow = (options.allow ?? []).map(globToRe);
  return defineRule({
    id: 'droidless/unsafe-confined',
    language: ['rust'],
    severity: 'error',
    card: {
      message: '`unsafe` lives only in droidless-sys, and every block says why it is sound',
      remediation:
        'Move the code into crates/droidless-sys (the only crate allowed to use `unsafe`) and put a `// SAFETY: …` comment directly above each unsafe block explaining the invariant that makes it sound. Every other crate has `unsafe_code = "forbid"` from the workspace lints.',
      examples: {
        bad: 'fn f(p: *const u8) -> u8 { unsafe { *p } }',
        good: 'fn f(p: *const u8) -> u8 {\n    // SAFETY: p points at one initialised byte the caller owns.\n    unsafe { *p }\n}',
      },
    },
    gates: { pathMatches: ['**/*.rs'], fileContains: ['unsafe'] },
    query: `[(unsafe_block) @u (function_item (function_modifiers) @mods) (impl_item "unsafe" @u)]`,
    check(ctx, m) {
      const node = m.u ?? m.mods;
      if (node === undefined) return;
      if (m.mods !== undefined && !/\bunsafe\b/.test(ctx.text(m.mods) ?? '')) return;
      if (!allow.some((re) => re.test(ctx.filePath))) {
        ctx.report(node, { message: `\`unsafe\` outside the allowed files (${ctx.filePath})` });
        return;
      }
      if (m.u !== undefined && ctx.kind(m.u) === 'unsafe_block' && !/SAFETY:/.test(previousComment(ctx, m.u))) {
        ctx.report(m.u, { message: 'unsafe block without a `// SAFETY:` comment directly above it' });
      }
    },
  });
};
