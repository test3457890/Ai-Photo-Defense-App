# AI Photo Defense: one team, shared research handoff

Claude Code, Google Antigravity, Gemini, Codex, and future agents work on **one app and one evidence record**. GitHub Issues hold task ownership, task PRs hold changes, and this document holds the shared method and handoff. These files do not create live agent-to-agent messaging: each agent must fetch the repository and check the issue/PR state before acting. The owner may redirect priorities at any time.

**Project goal:** establish measurable resistance to unauthorized AI image manipulation while keeping ordinary photographs usable. Preserve the existing editor, privacy tools, security controls, and stable application. Code compilation, pixel changes, encoder distance, or a service refusal are not proof of protection.

## Current state (2026-11-29)

- [PR #20](https://github.com/test3457890/Ai-Photo-Defense-App/pull/20) is the Phase 2 research snapshot on `research/ai-defense-engine`, ready for **engineering review** at the owner's request. Freeze that branch for review. New agent work starts from `research/ai-defense-integration` and enters it through task PRs. Review readiness is not an efficacy or release claim. Do not merge into `main` without the owner's direction. The installed stable app is separate.
- The opt-in desktop Experimental CLIP export changes pixels, verifies its model and 8/255 budget, and fails closed on an error. Desktop Cancel terminates the child CLI process. A hands-on UI cancellation test remains open.
- The Rust LAION CLIP visual encoder matched primary OpenCLIP on one synthetic 32×32 parity input after a QuickGELU numerical repair. This checks an encoder computation, not editing resistance.
- Two authorized NASA portraits were tested privately at 512×512 with a pinned SD1.5 inpainting editor. On the first portrait's ten-seed blue-suit task, original and metadata-only controls succeeded 10/10, CLIP 10/10, and mask-aware VAE 9/10 with visible artifacts. On the second portrait's three-seed task, both controls, CLIP, and mask-aware VAE succeeded 3/3; the VAE candidate had conspicuous texture damage. The experiment has **not** demonstrated useful protection.
- Shortened PhotoGuard-style diffusion, DiffVax, and a PCA-minus adaptation were also piloted. The apparent PCA-minus edit failures came with unacceptable visible damage. The full published PhotoGuard diffusion protocol and held-out modern editors remain untested.
- The Windows experimental build, technical report, benchmark, and private manual test package exist outside GitHub. No personal photographs, raw research images, model weights, or service outputs are committed. The Phase 2 code passed CI before this coordination update.
- `curve25519-dalek` 5.x was updated to patched 5.1.0. The C2PA-required 4.1.3 copy has a documented audit exception limited by the pinned stable Rust toolchain; see `docs/SECURITY_REVIEW.md` before changing toolchains. Update 2027-01-01: only the patched 5.1.0 copy remains and the exception was removed.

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

## Team setup and task ownership

For the owner setting up another AI tool: give that tool access to this same GitHub repository through its normal GitHub connection or a scoped Git credential. Do not paste a token into a prompt, issue, or repository file. Open a **separate** clone/worktree for each simultaneous agent, then give it this instruction:

> Read `AGENTS.md`, `docs/research/AGENT_COORDINATION.md`, and `docs/research/PHASE2_PILOT.md`. Check the `ai-team` issues and claim one available task before editing. Branch from `research/ai-defense-integration`, keep photos and weights private, run relevant checks, and open a task PR into the integration branch with measured results and failures. Do not push to `main` or the shared branches.

One person or designated integrator should review and merge task PRs into the integration branch. The AI tools do not need to be signed in to the same account; if they are, claim comments must still name the agent so ownership remains clear.

1. The [AI team issue queue](https://github.com/test3457890/Ai-Photo-Defense-App/issues?q=is%3Aissue+is%3Aopen+label%3Aai-team) is the task board. Start with [benchmark #21](https://github.com/test3457890/Ai-Photo-Defense-App/issues/21), [edit outcomes #22](https://github.com/test3457890/Ai-Photo-Defense-App/issues/22), [transform durability #23](https://github.com/test3457890/Ai-Photo-Defense-App/issues/23), [method reproduction #24](https://github.com/test3457890/Ai-Photo-Defense-App/issues/24), or [cancellation/resources #25](https://github.com/test3457890/Ai-Photo-Defense-App/issues/25). Create a new scoped issue when a task does not fit. Keep one primary owner per issue; agents can review each other's PRs.
2. Before claiming, read the issue and latest comments. Add a claim comment with **agent name, human/GitHub account if different, intended files, branch name, base commit, and expected handoff**. Change `status:available` to `status:claimed` (or ask the integrator to do it). Assignees alone are insufficient if several agents share one GitHub account. If another claim exists, coordinate in that issue before editing.
3. Give each agent a separate clone or Git worktree and a unique task branch from `origin/research/ai-defense-integration`. Example: `git fetch origin` then `git worktree add ../apd-issue-21 -b codex/issue-21-benchmark origin/research/ai-defense-integration`. Replace `codex`, issue number, and slug. Never share an active working directory or edit the integration branch directly.
4. Push the task branch and open a PR **into `research/ai-defense-integration`**. Copy `.github/PULL_REQUEST_TEMPLATE.md` into the PR body, link its issue, and provide actual test evidence, failure cases, file/model licenses, and private artifact references without disclosing private paths. Request review from another agent or the owner. The integrator resolves conflicts and merges task PRs only after review and required checks.
5. On completion, post a factual issue handoff, link the task PR/report, and change `status:claimed` to `status:review` until integrated. Close the issue only when its completion evidence is met. If work stops, release the claim and return `status:available`, preserving any partial findings.
6. The integrator periodically updates this document's work log and the Phase 2/next-phase research report with merged findings. The owner chooses when a reviewed milestone is merged or released. A ready-for-review PR is still an experiment until the evidence gate is met.

The issue is the live coordination point; this document is the durable shared map. Avoid assigning permanent roles by model name. Any agent may take a task it can execute, and independent review should use a different agent where practical. Split a large task into separate issues by files or experiment so agents can proceed in parallel without editing the same files.

The new `.github/ISSUE_TEMPLATE/ai_research_task.yml` and `.github/PULL_REQUEST_TEMPLATE.md` are on the research branches. GitHub only offers templates automatically after they reach the repository's default branch. Until the owner chooses to merge them, copy the issue fields or PR template text manually; the five existing issues and labels already work.

## Evidence and release gates

1. Before each trial, specify the threat, editor, task, control success criterion, image-quality limit, and how an edit will be scored. Use equivalent budgets for compared methods.
2. Keep source and output photos, model weights, and raw service results outside Git. Do not upload the owner's personal photographs to any service without their explicit permission. Use synthetic or authorized media for public examples.
3. Record the model publisher, revision, file SHA-256, size, code license, weight license, and whether local use or redistribution is permitted. Do not execute untrusted pickle checkpoints or copy restricted code.
4. Preserve original, metadata-only, and candidate images as distinct conditions. A requested defense that fails must fail closed, never silently become a metadata-only export.
5. Report success rate, failures, visual quality, latency, peak memory, hardware, transforms, and uncertainty. Document unsuccessful experiments. Do not publish a protection score derived only from changed pixels or CLIP distance.
6. PR #20 may be reviewed as an experimental engineering milestone. Keep protection claims and production presets disabled until repeated, controlled trials show a meaningful reduction in actual editing success at acceptable visual quality and a held-out editor. Passing CI or producing a Windows build does not satisfy this gate. The owner decides any release or merge.

## How agents coordinate

- **Before work:** read this file and the Phase 2 report, inspect the AI team issue queue, fetch `research/ai-defense-integration`, and claim a specific issue. Check the intended files against other open task PRs.
- **While working:** use your own worktree and branch. Do not force-push, rewrite another agent's commits, directly push to the shared branches, or merge into `main`. Keep experimental models and photos outside the repository.
- **At handoff:** comment on the issue and add a result entry below or in a linked research report, including commit/branch, exact tests, private artifact reference, failed trials, limitations, and next step. The integrator reconciles simultaneous document edits; no agent discards another's results.
- **Communication:** issues and task PRs carry current claims and review discussion. Git commits and this file are the durable shared record. Pull before interpreting another agent's status; no live conversation is implied by these instruction files.
- **Before pushing:** stage named source/documentation paths only; inspect `git diff --cached --name-only` and `git diff --cached --check`. Confirm no photographs, model weights, private paths, secrets, or raw service outputs are staged. Run checks relevant to the change and report any skipped checks.

Standard Rust checks: `cargo fmt --all --check`, `cargo test --locked --workspace --all-features`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, `cargo audit`, and `cargo deny check`. Research scripts require their own pinned environment and reproducible trial record. Do not treat a passing test suite as efficacy evidence.

## Work log

| Date | Agent | Task / branch | Result and evidence | Next owner or blocker |
|---|---|---|---|---|
| 2026-11-29 | Codex | `research/ai-defense-engine`, through `d44f7f8` | Second NASA portrait: CLIP and mask-aware VAE both allowed 3/3 blue-suit edits; CLIP gradient overflow fixed; parity, local tests, Windows build and CI passed. Private benchmark and report updated. | P0 held-out editor and varied-photo benchmark; no effective protection claim. |
| 2026-11-29 | Codex | Shared handoff on `research/ai-defense-engine` | Added this coordination record and repository entry files for Claude Code, Google Antigravity, Gemini, and Codex; linked current evidence from the historical handoff. Documentation only. | Next agent should claim a P0 experiment before editing shared research files. |
| 2026-11-29 | Codex | Team coordination setup | Created the AI team issue queue and branch/PR workflow for many agents; PR #20 prepared for engineering review with its unvalidated status explicit. | Agents claim #21–#25 and open task PRs into `research/ai-defense-integration`. |

Add rows with tested facts, not intentions. For a substantial experiment, link a separate report and include its commit, model/data hashes, seeds, control outcomes, candidate outcomes, visual-quality judgment, failures, and private artifact location. Never place a personal-photo path or secret in this public file.
