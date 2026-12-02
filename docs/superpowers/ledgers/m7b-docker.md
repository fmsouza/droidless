# SDD ledger — plan: docs/superpowers/plans/2026-12-01-m7b-docker.md

Branch m7/build-sign (shared with M7a, PR #7). Spec: docs/superpowers/specs/2026-11-30-droidless-design.md.
SDD workspace (gitignored): .superpowers/sdd/2026-12-01-m7b-docker/. Contracts: docs/superpowers/agents/.
M7a complete at 3ad5eca (ledger m7a-build-sign.md).

Carried from M7a's final review (pre-flight must place each in a task or rule it out):
- C1 `upload` is registered Never; with a locked vault it ends in "report this as a bug" (make it MayAsk).
- C2 a custom signing.uploadKey entry name is not scrubbed from keytool/jarsigner/sdkmanager/java_home children's environments.
- C3 a repository can commit a "checked" bundle under .droidless/build/check/ that `sign` then signs (the sign container mounts check/ too, D11).

Pre-flight: dispatched (opus), BASE 3ad5eca.
Pre-flight: returned — 42 findings (3 blocking, 18 should fix, 21 notes); written to m7b-docker-preflight.md.
Ruling: every ruling the pre-flight proposes (findings 1–42) is accepted as written — each is grounded in the code at 1e6759f and the spec — cost: if one is wrong, its task's review catches it against the code.
Ruling: finding 1 takes the single-script sigalg choice (keytool -list inside the sign container, checked by the host against the printed certificate) — one container start, and the host has no JDK — cost: shell text parsing of keytool's English output (-J-Duser.language=en).
Ruling: finding 18 refuses a local.properties naming an SDK in Docker mode, no overlay — the spec (L605–607) binds — cost: Android Studio users remove sdk.dir once per open; the overlay question joins "Waiting on the owner".
Ruling: finding 37 (C3) is docs only; no git child to refuse a tracked stage directory — a repository the user builds already chooses the bundle through Gradle — cost: a committed check/ bundle can still be signed by a native `sign` without `build`.
Ruling: finding 40 widens Task 0 part 0.1: every command that can read the secret store with a locked vault and is registered Never becomes MayAsk — a locked vault is ordinary for all of them — cost: those commands under --no-input give exit 23 rather than the bug error, which is the intended contract anyway.
Plan amendment: dispatched (sonnet) to fold the accepted rulings into the plan's tasks and decisions.
Plan amendment: af1c530, all 42 findings folded (Task 0 added: 0.1 locked-vault MayAsk widened, 0.2 custom key-name scrub).
c3c9349 broke program.md (a perl substitution with | as delimiter prefixed every line); repaired in 10b9d59 from its parent.
Task 0: dispatched (opus implementer), BASE 10b9d59.
Task 0: implementer DONE_WITH_CONCERNS (3e6a5e3, a128813): 30 Play commands MayAsk; provision plan with a locked vault under --no-input now exits 23 (was a blocker line); scrub on Places for require_jdk; create/import take entry. Review dispatched (opus).
Task 0: review ❌ spec, 2 Important (--entry OTHER still leaks the droidless.yml key name to keytool/java_home; docs/provision.md says plan exits 0 always), 4 Minor. Part 0.1's 30-command list confirmed complete; Gradle already scrubbed.
Ruling: `provision plan` with a locked vault under --no-input exits 23 — the spec's 23 is "input would be needed", and the old blocker named the wrong cause and fix — cost: a script that ran plan with a locked vault and --no-input now fails instead of printing a misleading blocker.
Task 0: fix round 1 dispatched (resumed implementer), FIX_BASE a128813.
Task 0: fix round 1 returned (faa2441, 30b5c36). Re-review dispatched (sonnet).
Task 0: fix round 1/5 (2 addressed, 0 open; commits a128813..30b5c36)
Task 0: complete (commits 10b9d59..30b5c36, review clean)
Task 1: dispatched (opus implementer), BASE 30b5c36.
Task 0: minor (deferred): M0-1 a wrong passphrase in provision plan becomes a misleading blocker (provision.rs:40); M0-2 docs/users.md:71 and listing.md:511 still say 'asks nothing'; M0-3 exit-23 tests accept any [input] refusal; M0-4 READS_THE_STORE is hand-kept (registry_test.rs:160).
Task 1: implementer DONE_WITH_CONCERNS (3dd7d39): amd64 manifest digests pinned 2026-12-01; local docker build + scan passed; extra exports OwnImage/own_image/build_image; ARG RECIPE after FROM; setup --docker without --image-only refused 64 until Task 2. Review dispatched (opus); pushed to run the image job.
Task 1: review ✅ spec, approved, 0 Critical, 0 Important, 7 Minor. ⚠️ the image job has not run on GitHub yet (CI on 253d3b9 decides; anonymous pull limits); ⚠️ binfmt on Linux aarch64 is pre-flight 32, owned by Task 3's text (plan L304).
Task 1: minor (deferred): M1-1 -xdev misses a VOLUME; M1-2 a symlink named like a D3 directory unreported; M1-3 names matched exactly (no licenses/, ndk-bundle/, system-images/); M1-4 the self-test exercises only the find half; M1-5 D3(a)'s guard never seen red; M1-6 setup.rs:29 doc line lacks --docker/--image-only; M1-7 a test name narrower than its test.
Ruling: D2 in the plan now orders `ARG RECIPE` after `FROM` — an ARG before FROM is visible only to FROM, so the label would be empty — cost: none.
Task 1: complete (commits 747f42a..3dd7d39, review clean; CI image job pending)
Task 2: dispatched (opus implementer), BASE 253d3b9.
CI 253d3b9: image job green on GitHub (D3 proof); every other job green except system-store (macos-15) cancelled unacquired (GitHub macOS capacity); re-ran the failed jobs.
CI 253d3b9 (re-run): green on every job, including image and system-store (macos-15).
Task 2: implementer DONE_WITH_CONCERNS (944c297): fill_pack takes Option tools + stdout_terminal (plumbed from main via Settings); extra exports; --docker --download --sdk refused 64 in setup.rs; manifest read with --pull never; no-terminal --download is 23 even with a full pack (pre-flight 27); setup.rs 991 lines. Review dispatched (opus).
Task 2: review ✅ spec, Needs fixes: 0 Critical, 1 Important (manifest lists the requested packages, not what the volume holds — a declined licence with sdkmanager exit 0 leaves a pack that claims packages it lacks), 9 Minor. Review Focus 2 clean: no path sends y without --accept-licenses. ⚠️ whether a real sdkmanager exits 0 on a declined licence is unknown — acceptance F records it.
Task 2: fix round 1 dispatched (resumed implementer), FIX_BASE 944c297.
Task 2: fix round 1 returned (f0aa463, 54da27d): manifest from the volume (pack_packages), exit 11 naming what did not land; setup's docker path split to commands/setup/docker.rs; Minors 2, 3 done. Re-review dispatched (sonnet).
Ruling: a command may keep a child module under commands/<name>/ when its file passes ~700 lines (setup/docker.rs) — AGENTS.md's row names the command's home, not a one-file limit — cost: one more path pattern for agents to know.
Task 2: fix round 1/5 (1 addressed, 0 open; commits 944c297..54da27d). New minors: read containers lack --network none; exit 11 prints no "Installed" line for what landed.
Task 2: complete (commits 253d3b9..54da27d, review clean)
Task 3: dispatched (opus implementer), BASE 54da27d.
Task 2: minor (deferred): M2-1 exit 23 with a full pack (docs, Task 5); M2-4 fill failure always blamed on sdkmanager; M2-5 pack.rs:415-424 failed can put a second ' — ' in an error (rule 8 — final wave must fix); M2-7 no stdin-terminal/stdout-not test; M2-8 only --yes of the exit-23 triggers tested; M2-9 fill_pack relies on its caller for half of pre-flight 31; plus read containers lack --network none, and no Installed line on exit 11.
Task 3: implementer DONE_WITH_CONCERNS (778e977): image_for/ImageChoice, require_pack_volume, Docker::runner public; pack read with --pull never fails for an unpulled project image; exec-format detection by a probe container after a failed build on non-x86 hosts; 125 → [run] 2, 126 unmapped; native build JSON gains docker: null. Review dispatched (opus).
Ruling: the pack read may pull a project `image:` (no --pull never for the project's image; droidless's own image stays --pull never, as it is built locally) — the build would pull it anyway a moment later — cost: the pull happens during the pack check, not the build.
Task 3: review ❌ spec, 1 Important (the pack read still uses --pull never for a project image: exit 125 before the build could pull it), 7 Minor; the probe and 125 mapping judged sound; 126 should carry the chmod hint.
Task 3: fix round 1 dispatched (resumed implementer), FIX_BASE 778e977.
Task 3: fix round 1 returned (52c2b1a): pulling pack read for a project image, dry run falls back to require_pack_volume; 126 → [build] 12 with chmod hint; probe Linux non-x86 only; the pulling read has no time limit; ensure_image logic repeated inline in build.rs. Re-review dispatched (sonnet).
Task 3: fix round 1/5 (1 Important + 2 Minor addressed, 0 open; commits 778e977..52c2b1a). New minors: the pulling pack read has no time limit (silent on a stalled registry; Ctrl-C ends it); has_image treats any non-zero inspect as absent.
Task 3: complete (commits 911f743..52c2b1a, review clean)
Task 3: minor (deferred): M3-2 Docker's stderr quoted unsanitised (pack.rs failed, with M2-5); M3-5 container tests not run red first; M3-6 docker version runs before cheap local refusals; M3-7 the Gradle cache volume can be unwritable with a project image.
Task 4: dispatched (opus implementer), BASE 52c2b1a.
Task 4: implementer DONE_WITH_CONCERNS (70cea8a): ran the ignored sign-container test once on colima with a throwaway key; prepare_for_docker added; script prints the certificate before choosing sigalg; signed-already text copied; pack size from docker system df; clean --all asks both questions first; sign --dry-run --docker runs context inspect; DOCKER_HOST honoured by context inspect on Docker 29.10.1. Review dispatched (opus).
Task 4: review ✅ spec, Needs fixes: 0 Critical, 1 Important (most sign-container tests lack the no-secret-outside-stdin assertion the Global Constraints require; sign_test.rs:512 partial), 8 Minor. Review Focus 3: no leak found in the code; the unix:// check through docker context inspect judged safe (fails closed on an old CLI).
Task 4: fix round 1 dispatched (resumed implementer), FIX_BASE 70cea8a.
Task 4: fix round 1 returned (d65ddf3): testkit secrets_outside_stdin (every 8-byte window raw and base64, -e names) in every listed test; proven red with two planted leaks; testkit gains base64. Re-review dispatched (sonnet).
Task 4: minor (deferred): M4-1 a failed keytool -list is hidden in the script's $(…) (container.rs:195–200); M4-2 no exec-format mapping for the sign container; M4-3 sign.partial path computed twice; M4-4 --pids-limit 256 counts JVM threads (may starve jarsigner on many-core hosts — final review to judge); M4-5 pack size is on-disk, not download; M4-6 clean --all hides Docker::require's Windows refusal; M4-7 signed-already text duplicated; M4-8 coverage gaps.
Task 4: fix round 1/5 (1 addressed, 0 open; commits 70cea8a..d65ddf3). New minors: the leak check is vacuous below 8 bytes; URL-safe base64 not scanned; sign_test's sign_container takes the first docker run.
Task 4: complete (commits 42e7352..d65ddf3, review clean)
Task 5: dispatched (sonnet implementer), BASE d65ddf3.
Task 5: implementer DONE_WITH_CONCERNS (4022480): docker.md, systems.md, nine pages updated; F1–F7 and the local.properties overlay question in Waiting on the owner; other pages' 'dry-run asks nothing' unchecked. Review dispatched (sonnet).
Task 5: review ✅ spec, Needs fixes: 0 Critical, 2 Important (stale "dry run asks nothing" on pages whose dry runs call context.play(); signing.md says the key is never in an environment variable, though the script exports the jarsigner password variables inside the container), 7 Minor; 36 claims sampled.
Task 5: fix round 1 dispatched (resumed implementer), FIX_BASE 4022480.
Task 5: fix round 1 returned (0f25196). Re-review dispatched (sonnet).
Task 5: fix round 1/5 (2 addressed, 0 open; commits 4022480..0f25196). Out of scope: signing.md:306, cloud.md:105, docker.md:354 still say a dry run asks nothing (sign --dry-run finds the key) — final wave.
Task 5: complete (commits 02cead3..0f25196, review clean)
Final review: dispatched (opus), range 3ad5eca..HEAD (all of M7b).
CI 02cead3: all green but real-jdk (macos-15) cancelled (capacity, as before); c53cf67's run decides.
CI c53cf67: green on every job (image, real-jdk ×3, test ×4, system-store ×4); sample skipped (D33).
Final review: With fixes — 0 Critical, 1 Important (I1: on Linux arm64 without binfmt the image build or the pack read fails first, so the promised binfmt error never shows; a reboot can send the user to refill the pack), 9 new Minor; must-fix: M2-5+M3-2 (raw Docker stderr / serde message can add a second " — "), signing.md:306 (enroll --dry-run may ask), local-daemon docs clause (a unix:// socket can forward elsewhere). Overturned: cloud.md:105, docker.md:354. M4-4 can wait. The image job's DROIDLESS_TEST_DOCKER step was green on c53cf67.
Ruling: the fix wave also adds `--pull never` to the sign container and refuses an `image:` naming `droidless:<tag>` other than `droidless`/`droidless:latest` — the key's container must only ever run the locally built image — cost: a user cannot name a droidless-tagged image of their own.
Final fix wave: dispatched (opus), FIX_BASE c53cf67.
Final fix wave: returned DONE_WITH_CONCERNS (c53cf67..8a3dddb, 11 commits): I1 amd64 probe with the pinned base (--pull missing on a real run, 600 s; dry runs pull nothing); M2-5/M3-2 quoted; sign container --pull never; image: droidless:<tag> refused; docs; N4, N7, N9 fixed; N5 docs only; N6 (build container's own image without --pull never) open. Re-review dispatched (opus).
Carried: `session_refuses_before_the_script_runs_when_there_is_no_terminal` times out under load (seen in M7a and M7b runs) — a flaky test for M8's pre-flight.
CI 8a3dddb: green on every job; sample skipped (D33).
Final re-review: clean — every finding addressed (I1, N1–N5, N7–N9, M4-2, Task 5 M1; N6 as ruled, its build-container half not load-bearing); 4 new Minors, all can wait (see the re-review). Out of scope: `quoted` let a leading "— " through — fixed in c56c1da with a red-first test.
M7b: complete. Next: mark pull request 7 ready, squash-merge once `ci` and `title` pass.
