// lanekeep/rules/restricted-imports.rule.ts
import { defineRule } from 'lanekeep';
import { appliesTo, matches } from 'lanekeep/patterns';

/** One forbidden import. `path` and `from` use the same `*` glob and `!` carve-outs as
 * `lanekeep/no-restricted-calls`, so an import restriction can mirror a call restriction. */
export interface ImportRestriction {
  /** The full path the `use` brings into scope, e.g. `std::process::Command`. */
  path: string;
  /** Where the restriction applies. Omitted means everywhere. */
  from?: string[];
  /** What to do instead. Carried into the message. */
  reason?: string;
  /** Only an import renamed with `as` is restricted: the plain import is legitimate, but a new
   * name hides the calls made through it from `lanekeep/no-restricted-calls`. */
  renamed?: boolean;
}

export interface RestrictedImportsOptions {
  restrictions?: ImportRestriction[];
}

interface Imported {
  path: string;
  renamed: boolean;
}

const join = (a: string, b: string): string => (a === '' ? b : b === '' ? a : `${a}::${b}`);

/** Splits a use list at its top-level commas. */
function splitTopLevel(list: string): string[] {
  const items: string[] = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < list.length; i += 1) {
    const c = list[i];
    if (c === '{') depth += 1;
    else if (c === '}') depth -= 1;
    else if (c === ',' && depth === 0) {
      items.push(list.slice(start, i));
      start = i + 1;
    }
  }
  items.push(list.slice(start));
  return items.map((s) => s.trim()).filter((s) => s !== '');
}

function expand(tree: string, prefix: string, out: Imported[]): void {
  const s = tree.trim();
  if (s === '') return;
  if (s.endsWith('}')) {
    const open = s.indexOf('{');
    const base = join(prefix, s.slice(0, open).replace(/::$/, ''));
    for (const item of splitTopLevel(s.slice(open + 1, -1))) {
      if (item === 'self') out.push({ path: base, renamed: false });
      else if (item.startsWith('self as ')) out.push({ path: base, renamed: true });
      else expand(item, base, out);
    }
    return;
  }
  const as = s.indexOf(' as ');
  if (as === -1) out.push({ path: join(prefix, s), renamed: false });
  else out.push({ path: join(prefix, s.slice(0, as)), renamed: true });
}

/** Every full path a `use` tree brings into scope: `std::{env::var, process::{self as p}}`
 * gives `std::env::var` and `std::process` (renamed). */
export function importedPaths(tree: string): Imported[] {
  const flat = tree
    .replace(/\/\/[^\n]*|\/\*[\s\S]*?\*\//g, '')
    .replace(/\s+/g, ' ')
    .replace(/\s*(::|\{|\}|,)\s*/g, '$1')
    .trim()
    .replace(/^::/, '');
  const out: Imported[] = [];
  expand(flat, '', out);
  return out;
}

export default (options: RestrictedImportsOptions = {}) => {
  const restrictions = options.restrictions ?? [];
  return defineRule({
    id: 'droidless/restricted-imports',
    language: ['rust'],
    severity: 'error',
    card: {
      message: 'a restricted call cannot be reached through a `use` import',
      remediation:
        '`lanekeep/no-restricted-calls` matches a call as it is written, so `use std::process::Command; Command::new(..)` would slip past it. Do not import the restricted item (or rename the module that holds it); go through the seam the message names, or move the code into the file that is allowed to make the call.',
      examples: {
        bad: 'use std::thread::sleep;\nfn wait() { sleep(DELAY); }',
        good: 'use droidless_core::Sleeper;\nfn wait(sleeper: &dyn Sleeper) { sleeper.sleep(DELAY); }',
      },
    },
    gates: { pathMatches: ['**/*.rs'], fileContains: ['use'] },
    query: `(use_declaration argument: (_) @tree) @use`,
    check(ctx, m) {
      if (m.tree === undefined || m.use === undefined) return;
      for (const imported of importedPaths(ctx.text(m.tree) ?? '')) {
        for (const r of restrictions) {
          if (r.renamed === true && !imported.renamed) continue;
          if (!matches(r.path, imported.path)) continue;
          if (!appliesTo(r.from, ctx.filePath)) continue;
          const how = imported.renamed ? 'renaming' : 'importing';
          const reason = r.reason ?? 'this import is not allowed here';
          ctx.report(m.use, { message: `${how} '${imported.path}' is restricted — ${reason}` });
          break;
        }
      }
    },
  });
};
