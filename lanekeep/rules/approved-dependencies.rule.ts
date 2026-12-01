// lanekeep/rules/approved-dependencies.rule.ts
import { defineRule } from 'lanekeep';

/** The reviewed external crates. Adding one is a security decision: say why in the PR, check its
 * maintenance and license (deny.toml), then list it here with its reason. */
const APPROVED = new Set([
  // Command-line parsing for the droidless binary.
  'clap',
  // Typed (de)serialisation of config and API payloads.
  'serde',
  // JSON reading and writing, including the --json output.
  'serde_json',
  // Wipes secrets from memory when they are dropped.
  'zeroize',
  // Runs the built binary in integration tests.
  'assert_cmd',
  // Fills a buffer from the operating system's random source (nonces, salts).
  'getrandom',
  // Reads and writes the YAML files that hold the listing and the config, with unknown fields refused.
  'serde-saphyr',
  // Temporary files and directories, for atomic writes and for tests.
  'tempfile',
  // Reads a passphrase from the terminal without echo.
  'rpassword',
  // Raw system calls: peer credentials, pidfd, rlimits, mlock, setsid.
  'libc',
  // Authenticated encryption of the file secret store.
  'aes-gcm',
  // Derives the file secret store's key from its passphrase.
  'scrypt',
  // Encodes ciphertext and salts, and small values kept inline in the Credential Manager, as text.
  'base64',
  // Hashes the Credential Manager's chunked values, so a value torn between two writes is never returned.
  'sha2',
  // The macOS Keychain, for the keychain secret store.
  'security-framework',
  // Hands the keychain the secret as CFData, so a put is one atomic update.
  'core-foundation',
  // The Linux kernel keyring, for the session secret cache.
  'linux-keyutils',
  // The Windows Credential Manager, named pipes and tokens.
  'windows-sys',
  // Parses and inspects the URLs that Google credentials point at (host, port, userinfo).
  'url',
  // The blocking HTTPS client for Google's token and API endpoints; rustls only, no async runtime.
  'ureq',
  // RS256 signing of the service-account JWT, locally; no decryption.
  'rsa',
  // Inflates the deflated entries of an Android App Bundle.
  'flate2',
  // Fake clock, sleeper and process runner for tests.
  'droidless-testkit',
]);

/** Tables that declare dependencies: [dependencies], [dev-dependencies], [build-dependencies],
 * [workspace.dependencies] and their [target.'cfg(..)'.*] forms. */
const DEP_TABLE_RE = /^\[\s*(?:workspace\.|target\.[^\]]+\.)?(?:dev-|build-)?dependencies(?:\.[^\]]+)?\s*\]/;
const WORKSPACE_TABLE_RE = /^\[\s*workspace\.dependencies(?:\.([^\]\s]+))?\s*\]/;
/** A dependency line that only points inside the workspace or at the central declaration. */
const LOCAL_RE = /\b(?:path\s*=|workspace\s*=\s*true)/;
const NAME_RE = /^"?([A-Za-z0-9_-]+)"?\s*=/;

export default defineRule({
  id: 'droidless/approved-dependencies',
  language: ['toml'],
  severity: 'error',
  card: {
    message: 'external crates are declared once, in the root [workspace.dependencies], and only from the approved list',
    remediation:
      'Member crates use `name = { workspace = true }`. A new external crate needs a review (maintenance, license) and an entry in APPROVED in lanekeep/rules/approved-dependencies.rule.ts.',
    examples: {
      bad: '[dependencies]\nclap = "4"',
      good: '[workspace.dependencies]\nclap = "4"\n\n# crates/x/Cargo.toml\n[dependencies]\nclap = { workspace = true }',
    },
  },
  gates: { pathMatches: ['**/Cargo.toml', 'cases/**/*.toml'] },
  query: `(document) @root`,
  check(ctx, m) {
    if (m.root === undefined) return;
    const lines = (ctx.text(m.root) ?? '').split('\n');
    const approve = (name: string, i: number) => {
      if (!APPROVED.has(name)) {
        ctx.report(m.root!, {
          message: `line ${i + 1}: \`${name}\` is not on the approved dependency list`,
        });
      }
    };
    let inDeps = false;
    let central = false;
    let header = '';
    lines.forEach((raw, i) => {
      const line = raw.trim();
      if (line.startsWith('[')) {
        inDeps = DEP_TABLE_RE.test(line);
        const ws = WORKSPACE_TABLE_RE.exec(line);
        central = ws !== null;
        header = line;
        // [*dependencies.foo] form: the table itself is the dependency.
        const named = /dependencies\.([^\]\s]+)\s*\]/.exec(line);
        if (inDeps && named) {
          const body = lines.slice(i + 1).join('\n').split(/\n\s*\[/)[0];
          if (central) {
            if (!LOCAL_RE.test(body)) approve(named[1].replace(/"/g, ''), i);
          } else if (!LOCAL_RE.test(body)) {
            ctx.report(m.root!, {
              message: `line ${i + 1}: ${line} must use \`workspace = true\` (declare it in [workspace.dependencies])`,
            });
          }
          inDeps = false;
        }
        return;
      }
      if (!inDeps || line === '' || line.startsWith('#')) return;
      if (LOCAL_RE.test(line)) return;
      const name = NAME_RE.exec(line)?.[1] ?? line;
      if (central) {
        approve(name, i);
      } else {
        ctx.report(m.root!, {
          message: `line ${i + 1}: \`${name}\` in ${header} must use \`workspace = true\` (declare it in [workspace.dependencies])`,
        });
      }
    });
  },
});
