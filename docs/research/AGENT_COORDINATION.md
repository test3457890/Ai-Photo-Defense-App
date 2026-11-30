# AI Photo Defense: shared research handoff

This is the shared work record for Claude Code, Google Antigravity, Gemini, and Codex. It is a file in Git, not a live chat or automatic agent connection. Each agent must pull the current branch and read it before starting. Update the work log below when a task changes hands. The owner may redirect priorities at any time.

**Project goal:** establish measurable resistance to unauthorized AI image manipulation while keeping ordinary photographs usable. Preserve the existing editor, privacy tools, security controls, and stable application. Code compilation, pixel changes, encoder distance, or a service refusal are not proof of protection.

## Current state (2026-11-29)

- Work on `research/ai-defense-engine`, the head of [draft PR #20](https://github.com/test3457890/Ai-Photo-Defense-App/pull/20). Keep the PR draft; do not merge it into `main` or label a preset effective until the evidence gate below is met. The installed stable app is separate.
- The opt-in desktop Experimental CLIP export changes pixels, verifies its model and 8/255 budget, and fails closed on an error. Desktop Cancel terminates the child CLI process. A hands-on UI cancellation test remains open.
- The Rust LAION CLIP visual encoder matched primary OpenCLIP on one synthetic 32×32 parity input after a QuickGELU numerical repair. This checks an encoder computation, not editing resistance.
- Two authorized NASA portraits were tested privately at 512×512 with a pinned SD1.5 inpainting editor. On the first portrait's ten-seed blue-suit task, original and metadata-only controls succeeded 10/10, CLIP 10/10, and mask-aware VAE 9/10 with visible artifacts. On the second portrait's three-seed task, both controls, CLIP, and mask-aware VAE succeeded 3/3; the VAE candidate had conspicuous texture damage. The experiment has **not** demonstrated useful protection.
- Shortened PhotoGuard-style diffusion, DiffVax, and a PCA-minus adaptation were also piloted. The apparent PCA-minus edit failures came with unacceptable visible damage. The full published PhotoGuard diffusion protocol and held-out modern editors remain untested.
- The Windows experimental build, technical report, benchmark, and private manual test package exist outside GitHub. No personal photographs, raw research images, model weights, or service outputs are committed. CI passed on the latest research code before this documentation update.
- `curve25519-dalek` 5.x was updated to patched 5.1.0. The C2PA-required 4.1.3 copy has a documented audit exception limited by the pinned stable Rust toolchain; see `docs/SECURITY_REVIEW.md` before changing toolchains.

Read `docs/research/PHASE2_PILOT.md` for current numbers and methods, `docs/research/AUDIT.md` and `MODEL_LICENSES.md` for research and license findings, and `docs/SECURITY_REVIEW.md` for security constraints. `HANDOFF.md` and `docs/research/CORE_MISSION_RECOVERY.md` contain earlier historical snapshots; their old one-photo or no-editor-test statements do not supersede the Phase 2 report. Check code and fresh results before repeating any status claim.

## Next work, in order

| Priority | Task | Evidence needed to close it |
|---|---|---|
| P0 | Build a varied, rights-cleared multi-photo benchmark with successful original and metadata-only controls. Include more than one local editor, with at least one held-out modern editing model when its license and hardware allow it. | Exact photo provenance and hashes kept privately; editor/checkpoint versions and hashes; identical prompts, masks, seeds, settings, raw outcomes, repeats, and failed-control exclusions. |
| P0 | Evaluate an actual defense against clothing, expression, face replacement, background replacement, and object insertion/removal. Test identity and subject-specific training in separately designed authorized experiments. | Paired edit success and image-quality results. Log refusals, model failures, and unscorable outputs separately. Have a human inspect images as well as task-specific metrics. |
| P0 | Test durability under JPEG, resizing/cropping, screenshots, real platform recompression where permitted, denoising, upscaling, and perturbation removal. | Repeat the same paired editor tasks after each transform. Label simulations as simulations. |
| P1 | Reproduce promising permissively licensed methods in isolated research code before a Rust port. Prioritize full PhotoGuard diffusion, VETO feasibility against modern joint-attention editors, BlurGuard-style purification resistance, and applicable identity/training methods. | Paper/reference-method differences, code and weight licenses, safe model formats, quality-matched ablations, runtime and memory. Record negative results. |
| P1 | Investigate whether compatible techniques improve each other. | Each component alone and the combination on the same held-out tests and pixel/quality budget. No preset based on surrogate scores alone. |
| P1 | Complete CLIP cancellation/resource tests and CPU/GPU measurements. | Hands-on desktop Cancel test, no final export after cancellation, bounded memory/runtime, repeatable CPU and GPU measurements. |
| P2 | Integrate a defense option into the desktop only after a benefit survives the above tests. | Clear capability/limit labels, before/after view, progress and cancellation, fail-closed verification, and retained metadata-only export distinction on Windows, macOS, and Linux. |

Do not spend substantial time on unrelated editor features or cosmetic changes while P0 is unresolved. A failed method should lead to a different method or testable hypothesis, not repeated claims based on a stronger surrogate score.

## Evidence and release gates

1. Before each trial, specify the threat, editor, task, control success criterion, image-quality limit, and how an edit will be scored. Use equivalent budgets for compared methods.
2. Keep source and output photos, model weights, and raw service results outside Git. Do not upload the owner's personal photographs to any service without their explicit permission. Use synthetic or authorized media for public examples.
3. Record the model publisher, revision, file SHA-256, size, code license, weight license, and whether local use or redistribution is permitted. Do not execute untrusted pickle checkpoints or copy restricted code.
4. Preserve original, metadata-only, and candidate images as distinct conditions. A requested defense that fails must fail closed, never silently become a metadata-only export.
5. Report success rate, failures, visual quality, latency, peak memory, hardware, transforms, and uncertainty. Document unsuccessful experiments. Do not publish a protection score derived only from changed pixels or CLIP distance.
6. Keep PR #20 draft until repeated, controlled trials show a meaningful reduction in actual editing success at acceptable visual quality and a held-out editor. Passing CI or producing a Windows build does not satisfy this gate. The owner decides any release or merge.

## How agents coordinate

- **Before work:** read this file and the Phase 2 report, fetch `research/ai-defense-engine`, inspect `git status`, PR #20, and open checks. Put a short claim in the work log: agent, task, branch, intended files, and base commit. Check for another claim on the same files.
- **While working:** use a separate worktree or task branch from the research branch for overlapping work. Do not force-push, rewrite another agent's commits, or merge into `main`. Keep experimental models and photos outside the repository. Small independent changes may be integrated into the research branch after review.
- **At handoff:** add a result entry below or in a linked research report, including commit/branch, exact tests, artifact location outside Git, failed trials, limitations, and next step. Push the updated document so other agents can read it. If simultaneous Git edits conflict, reconcile both entries; do not discard another agent's results.
- **Communication:** Git commits, this file, and draft PR #20 are the durable shared record. Agents do not have a live conversation just because these instruction files exist. Pull before interpreting another agent's status. Use the PR discussion for a blocking question or review finding, with enough context to reproduce it.
- **Before pushing:** stage named source/documentation paths only; inspect `git diff --cached --name-only` and `git diff --cached --check`. Confirm no photographs, model weights, private paths, secrets, or raw service outputs are staged. Run checks relevant to the change and report any skipped checks.

Standard Rust checks: `cargo fmt --all --check`, `cargo test --locked --workspace --all-features`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, `cargo audit`, and `cargo deny check`. Research scripts require their own pinned environment and reproducible trial record. Do not treat a passing test suite as efficacy evidence.

## Work log

| Date | Agent | Task / branch | Result and evidence | Next owner or blocker |
|---|---|---|---|---|
| 2026-11-29 | Codex | `research/ai-defense-engine`, through `d44f7f8` | Second NASA portrait: CLIP and mask-aware VAE both allowed 3/3 blue-suit edits; CLIP gradient overflow fixed; parity, local tests, Windows build and CI passed. Private benchmark and report updated. | P0 held-out editor and varied-photo benchmark; no effective protection claim. |
| 2026-11-29 | Codex | Shared handoff on `research/ai-defense-engine` | Added this coordination record and repository entry files for Claude Code, Google Antigravity, Gemini, and Codex; linked current evidence from the historical handoff. Documentation only. | Next agent should claim a P0 experiment before editing shared research files. |

Add rows with tested facts, not intentions. For a substantial experiment, link a separate report and include its commit, model/data hashes, seeds, control outcomes, candidate outcomes, visual-quality judgment, failures, and private artifact location. Never place a personal-photo path or secret in this public file.
