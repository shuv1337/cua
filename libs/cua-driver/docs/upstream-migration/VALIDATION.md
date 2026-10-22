# Migration validation — October 22, 2026 (PDT)

**Scope correction (user, October 22): this personal fork targets only the
existing Arch Linux host. Windows/macOS qualification is no longer a gate.**
The Windows run was cancelled and its fork workflow disabled; the disposable
macOS worker was stopped. The separate macOS fork is untouched. Remaining work
is bounded local native validation, a matching artifact pair, and practical
fresh-session deployment/rollback. Historical cross-platform work below is not
a requirement to resume.

**Not deployment-ready.** Phase 1 preservation is complete. The five focused
Phase 2 fixes are implemented and pass local hermetic/contract validation.
Phase 3 ports and disposable native development checks have since progressed
below. Target-package certification and cutover remain open.

## Implemented behavior

- L8/La8 PNG resizing preserves color format, alpha, dimensions and pixels;
  RGB/RGBA remain covered by the same owner test.
- Recording argv preserves `--video`, `--no-zoom` and `--scale` on either side
  of paths. Invalid/missing values, unknown options and extra paths fail before
  daemon or filesystem access. Help and generated CLI reference are updated.
- A recording owns a reference-counted idle protection for its exact private
  session key. Replacing/stopping/dropping the recorder releases protection.
  Acquisition cancels only a racing deferred idle end, not explicit teardown.
  The ownerless backstop checks ownership under the recorder mutex. Finalized
  trajectories identify `manual`, `session_end` or `idle_ttl` termination.
- Unix daemon connection establishment retries only transient failures for
  at most 1.5 seconds. Linux uses nonblocking AF_UNIX connection attempts so a
  full listen backlog cannot hang or masquerade as an established connection.
  Missing sockets fail promptly. No request is re-sent after dispatch; the
  upstream daemon-required CLI behavior replaces the old fallback guard.
- Linux recording window resolution requires an exact stable ID or one unique
  PID-owned window. Ambiguous PID-only targets and exact foreign-toplevel IDs
  from another connection produce unavailable evidence, never first-window
  capture. Full-output Wayland capture is still explicitly full-output.

## Phase 2 checkpoint evidence (historical, not current certification)

Logs are under `~/.cache/cua-upstream-migration-20261022/evidence/`.

Production source tested:
`564a509071ccfea237facca34573929506b7eed7`. Subsequent
`98d99ac639f0959015bdd20aaf6ef08b456a197a` only synchronizes nine existing
canonical skill texts into the SDK bundle; the final checkpoint adds only
migration documentation. No production Rust changes followed that checkpoint
before Phase 3 resumed.

- `full-hermetic-tests.log`: complete core, SDK and CLI crates passed, including
  their default integration tests and doctests; ignored desktop tests remain
  unverified. This was rerun after restoring all five mutations.
- `core-final-tests.log`: whole core library, 1,087 passed, 1 ignored.
- `sdk-final-tests.log`: whole SDK library, 103 passed.
- `cli-unit-tests.log`: whole CLI binary unit suite, 347 passed.
- `cli-final-tests.log`: recording CLI process tests (3), command help (1),
  protocol/schema tests (4), all passed. A private fake daemon observes the
  actual CLI's directory/video arguments; no video capture is started.
- `recording-window-tests.log`: all 4 Linux recording-hook owner tests passed.
- `linux-hermetic-tests.log`: the whole Linux crate passed with inherited GUI
  session selectors removed: 712 unit tests and 8 integration tests passed;
  30 desktop-dependent tests remained ignored. No test was excluded by name.
- Native AF_UNIX backlog recovery, fragmented replies, missing socket refusal,
  and no reconnect/replay after a lost reply are exercised in the core suite.
- CLI reference was generated from the built binary using the repository's
  `scripts/docs-generators/cua-driver.ts`, not hand-edited snapshots.
- `docs-check.log`: generated CLI/MCP reference drift check passed.
- `clippy.log`: affected crates' `--all-targets` Clippy passed with warnings
  in unchanged files. Cargo formatting and `git diff --check` passed.
- `preservation-check.json`: original checkout diff/status, installed artifact
  hashes, resolved executable links and rollback copies all remain unchanged.

`mutation-results.json` records five caught mutations: removal of grayscale
support, recording-owner protection, transient connect retry, correct scale
argument consumption, and unique PID-window selection. Each corresponding
owner test failed by assertion (not compilation failure). All mutations were
restored before the final verification runs. A filtered owner test is
development evidence, not a substitute for a whole-crate or desktop matrix.

## Baseline limitations retained, not hidden

The unchanged Linux overlay test
`overlay::tests::unreported_arrival_releases_the_waiter_after_the_cap` fails at
`started.elapsed() >= ARRIVAL_WAIT_CAP`. It failed in parallel and serial
whole-crate runs here (711 passed, 1 failed, 10 ignored), and in a separate
untouched `85e2b1318` worktree (710 passed, 1 failed, 10 ignored).
See `library-tests.log`, `library-tests-serial.log` and
`stock-platform-linux-tests.log`. This test assumes an X11 command queue, but
the inherited Wayland session selectors route away from it before the wait.
Serial execution alone does not resolve it. The complete crate passes in a
headless environment without changing or weakening the test:

```bash
env -u DISPLAY -u WAYLAND_DISPLAY -u HYPRLAND_INSTANCE_SIGNATURE \
  -u XDG_SESSION_TYPE -u DBUS_SESSION_BUS_ADDRESS \
  cargo test --locked -p platform-linux -- --test-threads=1
```

The test's dependence on inherited session state remains a workflow papercut
(`pc_8dc82db94527`); the failed runs remain available alongside the passing run.

`libs/cua/scripts/sync-skills.sh --check` also fails on the untouched release
tag: nine other vendored skill files already differ from their canonical
sources. This was repaired mechanically with the canonical sync script in
`98d99ac63`; the complete drift gate now passes. No edits were made to the
original checkout. See `stock-skill-drift.log`; papercut `pc_19a6904e1c3d` is
resolved against that commit and verified gate.

At the Phase 2 checkpoint, no hosted CI, Nix certification, macOS/Windows native run, plugin CTest/ALPM
lifecycle run, complete desktop matrix, hyprutils 0.14.3 qualification, fresh
session cutover or full-environment rollback has been claimed. Linux timing
tests and source-level coverage do not qualify native input or cleanup.

## Phase 3 development evidence (not stable-candidate certification)

The larger ports now include capture topology/source authority, original-resource
held cleanup, immutable recording frames and ordered observation publication.
Current semantic routing retains contributor-owned #5574, with the original
linked Victor Vogel authorship. Private uncertain-source errors share upstream's
`InputMayHaveLanded` type so they cannot bypass token/batch no-replay checks.

- `phase3-held-tests.log`: whole core library 1,113 passed / 1 ignored; whole
  Linux library 792 passed / 10 ignored. These are implementation iterations,
  not the complete post-integration native matrix.
- `phase3-profile-tests-final.log`: 139 packaging/profile/recipe tests passed,
  including schema-3 typed IME extension binding and source/kit-option refusal.
- `arch-plugin-native-launch-build.log`: the production plugin and all 23 CTests
  passed inside a fully updated disposable Arch container with Hyprland
  0.56.2-4 and hyprutils 0.14.3-1. Build used input ON, test input/trace OFF,
  and retained IME guard ON. This working-source smoke is not package certification.
- `phase3-native-hidden-smoke.log` and `...hidden-smoke-early-map.log`: retained
  **failures**. The first Lua adaptation allowed the main window onto workspace
  5; an early move/setprop adaptation also lost primary focus. These tests did
  not pass, and their actions were never replayed to manufacture a pass.
- `phase3-native-hidden-plugin-smoke.log`: the replacement synchronous native
  guard passed the strengthened fixture. Splash, main, token-inheriting child
  and a modal 12 seconds later stayed hidden, even after the launching Driver
  exited. Independent GTK focus-out, ordered compositor focus events and
  monitor workspace snapshots remained unchanged. Only test-owned processes
  were killed; pidfds bound cleanup to their inspected process incarnation.

The disposable parent is rootless Sway on headless outputs with NVIDIA CDI,
not the home compositor. Its xdg-shell global uses wlroots' real v6 support
because Aquamarine unconditionally requests v6 while Sway requests v5. This
parent-only adapter and the startup capability-event workaround are preserved
under `arch/`, alongside exact container/image and package identities. Target
Hyprland, hyprutils and the tested plugin are not protocol-shimmed. This is an
environment limitation/provenance fact, not permission to alter the live host.

Both native fixture binaries are integrated into the canonical Linux native/all
runner on an explicitly prepared disposable dual-output desktop. They are no
longer manual-only inventory exceptions. Stable-candidate execution still needs
the complete required input/capture/recording/cleanup/IME matrix and artifact
hashes, followed by package transaction, restart and rollback qualification.

## Phase 4 qualification progress (still not deployment-ready)

The reviewed `030542ed727c85f8f65afe2af8fdab990a9c92e5` candidate was published
to the public fork with explicit user approval. No PR, tag or release was created.
Its exact-source production plugin built in updated disposable Arch with input
ON, test-input/trace OFF and the retained IME guard ON. All 23 CTests passed.
Its profile-bound `0.38.0-4` package passed isolated ALPM install, remove,
reinstall and dependency refusal (`arch/lifecycle-030542ed7/RESULT.json`). These
are package lifecycle results, not complete desktop certification or rollback.

### Environment evidence

- The NVIDIA nested desktop passed hidden-launch development checks but both
  per-window export and independent output capture timed out. Native capture
  preflight did not pass there; those failures remain in the evidence directory.
- An isolated KVM guest uses the same Arch package set with native DRM/virtio-GPU
  instead. Independent output capture and identified Electron window capture
  pass (`arch-qemu-window-capture-preflight-2.log`). Neither host input nor the
  installed host compositor is used. Its rootless container export needed UID/GID
  translation before conversion to a VM filesystem; that setup failure is retained.
- Native canonical preflight exposed missing test-owned sentinel setup: its
  focus-loss canary clears fullscreen, but its restoration handled only Sway.
  The corrected exact-address Hyprland setup verifies actual fullscreen state
  and leaves all strict occlusion/focus checks intact. The existing canonical
  preflight owner passes with video (`phase4-fullscreen-native-owner-test.log`).
- The complete X11 matrix attempt reached 132 passing result cells and 4 failing
  cells, and exited nonzero. The missing-Tk fixture prerequisite was provisioned
  afterward without changing the measured Hyprland/hyprutils package versions.
  GTK scroll failures found an offscreen fixture target after multi-selection
  controls increased its height. These failures are not counted as native passes.

### Regressions found by native owners

- `9fc6f8501` fixes a migration regression in read-only `verify_state` observations:
  they intentionally have no capture-publication binding. Only authoritative
  requested screenshots may reserve publication state. Existing GTK3 owner failed
  on `030542ed7`, then passed with stable predicates and a final PNG
  (`phase4-readonly-native-owner-test.log`). No duplicate weaker test was added.
- The unisolated whole-testkit run exposes an existing environment-dependent
  cursor-oracle assertion on this Wayland host (125 passed, 1 failed). Removing
  inherited desktop selectors gives 126 passing tests and passing doctests in
  `phase4-sentinel-hermetic-isolated.log`. This is not a native qualification claim.
- The corrected GTK fixture passed all 37 native X11 owner rows, including
  `verify_state` and pixel scroll; the desktop-scroll owner also passed.
- Native plugin wheel delivery omitted detent metadata. The correction sends
  exactly one of `axis_discrete` (v5–v7) or `axis_value120` (v8+), retaining
  fractional legacy values as smooth-only. All 24 plugin CTests and 139 package
  controls pass; the real native foreground input owner now passes. Its held
  release fixture also needed coordinate-less arguments matching the current
  public schema. Final exact-source local execution is pending.
- The native IME owner passed real mapped-pixel, backing-surface destruction,
  compositor survival and popup recreation checks with the retained guard.
  Evidence is in `phase4-ime-native-development.log` and its retained PNGs.

### Distribution and scope

- Windows/macOS work was stopped on the user's scope correction. The unused
  Windows updater-test change was reverted. Access briefings and partial results
  are archived in the local evidence directory, not maintained as fork gates.
- Checked component release `cua-driver-rs-v0.38.0`: its assets exist, and GitHub
  marks it prerelease. That flag is not the distribution authority. The canonical
  Unix installer currently resolves its baked **0.37.0**, verified from
  `https://cua.ai/driver/_install-rust.sh`. No claim that the canonical path ships
  0.38.0 is made. This migration uses explicit source-built/profile-bound artifacts.
- At the user's request, 126 unrelated fork workflows were disabled. Only the
  initially requested Windows E2E workflow remained active, and that was disabled
  too when the user narrowed the fork to local Arch. Prior states and the
  readback are preserved in `fork-workflows-before.jsonl` and
  `fork-workflows-disabled.json`; no upstream setting was changed.

`preservation-check-phase4.json` verifies the original checkout status/diff and
all installed artifact hashes still match the preserved baseline. Remaining local
native checks, fresh-session restart, practical rollback, host cutover and
post-deployment verification remain open. No “done done”
notification has been sent.

## Next gate

Freeze the local Arch candidate, build its matching profile-bound artifacts,
finish the bounded native checks and practical rollback, then ask for the
fresh-session cutover. Do not install a development smoke as the default
CLI/MCP/plugin pair or relabel preserved rollback bytes as a tested environment.
Windows/macOS work and additional certification expansion are out of scope.
