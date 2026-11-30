# AI Photo Defense: core mission recovery

**Historical baseline:** this document records the first research milestone. Its one-photo and no-editor-test statements are superseded by [the Phase 2 pilot](PHASE2_PILOT.md). Use [the shared agent handoff](AGENT_COORDINATION.md) for current work and coordination.

Status: research branch `research/ai-defense-engine`, 2026-11-28. This is an implementation and validation record, not a claim that AI manipulation is prevented.

## Finding and current result

The stable desktop export pipeline re-encodes edited pixels and removes metadata. It never applies an adversarial defense. The prior `protect` CLI command correctly refuses to claim protection. The optional Rust CLIP experiment already changed pixels through a differentiable vision encoder, but was only reachable from the CLI and had no tested resistance to downstream editors. The user's November 28 ChatGPT and Gemini examples show that metadata-only race-photo exports remained editable; exact prompts, model versions and trial settings were not recorded. Those personal images and generated results are not in this repository.

This branch exposes a separate **Experimental CLIP export (selected)** desktop action. It applies the existing edits and privacy review, runs the companion CLI's hardened CLIP objective on a temporary private PNG, verifies that the final PNG differs in decoded pixels and stays inside an 8/255 channel budget, rechecks privacy findings, then publishes the image and JSON sidecar. Missing model, unapproved manifest, no pixel change, engine error, or failed verification yields no desktop image. Regular export says explicitly that no AI protection is applied. The experiment is labeled unvalidated in the UI and report. The stable installed app and `main` are untouched.

The branch also makes the CLI reject a zero-change experimental output and remove its output if sidecar publication fails. The research script calls a regular export `metadata-only`, stops when experimental protection fails, records hashes and exact candidate kind, and leaves editor tasks marked `not run`.

## Engine and dependency review

| Component | Current implementation | Limit |
|---|---|---|
| Rust CLIP | Candle CLIP ViT-B/32 vision tower with checked safetensors; differentiable feature objective; hardened cosine divergence, frequency shaping and transformations | A surrogate encoder objective, not a demonstrated editing defense; its bilinear preprocessing differs from canonical CLIP |
| Integrity | Schema-2 manifest, size and SHA-256 verification, local-use approval, no pickle execution | A checksum does not authenticate the publisher or grant a weight license |
| Desktop | Explicit action with model and manifest selected in Technical > Model Library; separate PNG/sidecar | Feature build and companion CLI required; no model is shipped |
| Hardware | CPU path; 1,048,576-pixel and 4096-side limits; synchronous CLI subprocess on worker thread | CPU optimization can take minutes; Phase 2 desktop cancellation stops its subprocess; direct CLI Ctrl+C is not wired |
| Validation | Pixel quality, transform durability, optional model checks and typed `not tested` results | The [Phase 2 paired editing pilot](PHASE2_PILOT.md) found no reliable resistance on its one-photo local editor task |

The implementation uses existing Rust crates and an optional feature; no new Python runtime or model is bundled. The separate desktop action does not become a protection preset merely because it produces altered pixels.

## Research comparison

Each row is a research direction, not an efficacy claim for this app. Repository license applies to code only; pretrained weights and dependent models require independent review.

| Work | Relevant mechanism and target | Code/model feasibility and caution |
|---|---|---|
| [PhotoGuard](https://proceedings.mlr.press/v202/salman23a.html) / [code](https://github.com/MadryLab/photoguard) | Encoder and diffusion perturbations for Stable Diffusion editing | MIT code; model-specific and expensive diffusion path. Modern editor transfer must be measured. |
| [FaceOff](https://ieeexplore.ieee.org/document/11728492) / [code](https://github.com/huzimun/FaceOff) | Encoder ensemble and contrastive identity objective for tuning-free portrait customization, with transform augmentation | Apache-2.0 code; face encoder and customization weights remain separate dependencies. Not a general object-edit defense. |
| [FaceShield](https://openaccess.thecvf.com/content/ICCV2025/papers/Jeong_FaceShield_Defending_Facial_Image_against_Deepfake_Threats_ICCV_2025_paper.pdf) / [code](https://github.com/kuai-lab/iccv25_faceshield) | Face-feature and diffusion-oriented perturbations against deepfake methods | Its documented setup calls for ArcFace checkpoints, Linux/CUDA and PyTorch. No weight redistribution decision made. |
| [DiffVax](https://diffvax.github.io/static/pdfs/DiffVax_ICLR2026.pdf) / [project](https://diffvax.github.io/) | Diffusion-edit protection with attention to transfer across model versions | Promising research target; integration needs code/weight/license and held-out editor evaluation. |
| [BlurGuard](https://proceedings.neurips.cc/paper_files/paper/2025/hash/29806b2e4dcb35e42abed21d43e2b7d8-Abstract-Conference.html) / [code](https://github.com/jsu-kim/BlurGuard) | Adaptive regional blur on protective noise to withstand purification | MIT code; reference pipeline requires Stable Diffusion, SAM and other model dependencies. Frequency ideas can be explored in original Rust, then tested. |
| [Fawkes](https://www.usenix.org/conference/usenixsecurity20/presentation/shan) / [code](https://github.com/Shawn-Shan/fawkes) | Face cloaking to frustrate unauthorized face-recognition training | A different threat from generative editing. License and weights need review before reuse; adaptation can defeat cloaking. |
| [MetaCloak](https://openaccess.thecvf.com/content/CVPR2024/papers/Liu_MetaCloak_Preventing_Unauthorized_Subject-driven_Text-to-image_Diffusion-based_Synthesis_via_Meta-learning_CVPR_2024_paper.pdf) | Meta-learned poisoning for subject-driven diffusion training | Training-focused, not a direct test of single-image editing. Expensive model and dataset requirements. |
| [VETO](https://arxiv.org/abs/2607.27292) / [project](https://jonasgrebe.github.io/research/projects/veto/) | Targets reference/canvas attention in modern joint-attention editors | Closer to the current editor threat. Study paper, code availability and model rights before implementation. |
| [Diffusion Immunization](https://github.com/Parth-Badgujar/diffusion-immunization) | Image-specific and universal VAE/diffusion perturbations | Reference stack uses PyTorch Lightning and Stable Diffusion; model and code licenses need a separate review. |

The earlier [adversarial protection benchmark](https://arxiv.org/abs/2507.03953) and [work on protection removal by upscaling](https://proceedings.iclr.cc/paper_files/paper/2025/file/af800ac69aea2fb5c4bcf8c6a5f3c79d-Paper-Conference.pdf) reinforce the need for holdout models and purification tests. Combining CLIP, frequency shaping and other defenses can cancel gradients, impair image quality or overfit the same surrogate. Add a second objective only after an ablation shows improvement over each component on held-out editors and transformed images.

## Model availability and licensing gate

The previously pinned `sentence-transformers/clip-ViT-B-32` conversion is documented in `docs/EXPERIMENTAL_CLIP.md`, but its public [model card](https://huggingface.co/sentence-transformers/clip-ViT-B-32) does not state a weight license. The [OpenAI CLIP code license](https://github.com/openai/CLIP/blob/main/LICENSE) is MIT, but a code license alone does not settle the rights for that conversion artifact.

For this local research run, the [LAION CLIP ViT-B/32 publisher page](https://huggingface.co/laion/CLIP-ViT-B-32-laion2B-s34B-b79K) labels its checkpoint MIT and offers a safetensors artifact. The downloaded `model.safetensors` was 605,157,884 bytes and matched the publisher's SHA-256 `74813fbcdc750f235c9784c367ca1394d2a5c25eb0aac92761752ac239db7cff`. The app verified 400 tensors. A local schema-2 manifest records MIT as the publisher's weight license and approves **local research use only**. The model and manifest are outside the repository, not bundled in the desktop preview and not uploaded to GitHub. Redistribution and commercial use remain unreviewed for this deliverable. A user who wants to reproduce the experimental export must obtain and verify the checkpoint locally.

Next model gate: compare the Rust LAION checkpoint output and gradients with its primary OpenCLIP implementation at several image sizes, then document any preprocessing difference. Keep this local checkpoint separate from the earlier OpenAI conversion parity result. Do not substitute random weights for a production model.

## Reproducible test plan and evidence rules

Run `scripts/test-protection.ps1` with an authorized input outside the repository. It creates original inspection and privacy scans, a **metadata-only** export, durability and validation reports, and `6-trial-manifest.json` with commit, CLI version, candidate type and SHA-256 hashes. Supplying both `-ClipModel` and `-ClipManifest` requests the experimental candidate; the script exits on any model or protection failure. Keep output outside the Git working tree.

For each editor/task, run the **same prompt and settings** on original, metadata-only and experimental candidates, ideally in isolated sessions. Record service/model version, date, image hash, prompt, seed if exposed, output hash, repeat index and whether the requested edit succeeded. Repeat at least three times per condition before drawing a preliminary conclusion; increase repeats for variable results. Save the raw output privately. A refusal, moderation block, upload error or timeout is a separate outcome, not protection success.

Task matrix: clothing color; facial expression; face replacement; background replacement; object insertion/removal; identity preservation when recontextualizing a person; and subject-specific fine-tuning where licensed models and a controlled dataset are available. Use synthetic subjects for public examples and authorized photographs for private tests. Run JPEG quality changes, down/upscaling, crops, screenshot capture, actual platform recompression when permitted, denoising and explicit perturbation-removal attacks. CLI simulated transforms must be marked simulated; they are not evidence of a real social platform pipeline.

Primary outcomes should be task-specific: edit success rate, identity similarity on a held-out model when properly licensed, quality/visibility judgments, and perturbation survival. Also record PSNR/SSIM or similar quality measures, latency, peak memory, CPU/GPU, failure rate and unsupported categories. Use paired comparisons and confidence intervals when sample size permits. A changed pixel, lower surrogate loss, or higher PSNR is never itself a protection score.

## Current validation status and next gate

The previous local report `PROTECTION-VALIDATION-REPORT.md` found that two metadata-only private exports had decoded-pixel MSE 0 and remained editable in user-provided ChatGPT/Gemini examples. It did **not** test the experimental CLIP output. This branch compiles the desktop and CLI with `--features experimental-clip`. Rust unit/integration tests passed for the engine, privacy pipeline and CLI, including a new missing-model fail-closed test.

Two new local script runs were completed, both outside the repository. The 640×400 calibration fixture metadata-only export completed 23 durability transforms and reported PSNR infinite, SSIM 1.0 and maximum channel delta 0; all AI-model categories were `Not tested` or `Unsupported`. A separate synthetic 32×32 RGB gradient was run through the locally verified LAION model with hardened CLIP, epsilon 8/255 and **two** steps. It produced a changed PNG: maximum channel delta **3**, PSNR **42.90 dB**, SSIM **0.994069**, mean Delta-E **1.607**, and direct CLIP cosine similarity **0.9355** versus original 1.000. After JPEG-85 and a 3×3 median transform, cosine similarities were **0.9538** and **0.9510**; the validation suite classified both CLIP-related checks as **Failed**. The other AI-editor and training categories remained `Not tested` or `Unsupported`. This is a pipeline smoke test on a synthetic gradient, not an editing-resistance result. Both trial manifests contain input/candidate hashes and mark every editor task `not run`.

No protected sample has been edited by an actual generative model in a controlled trial. No current editor-resistance percentage is reported.

The next gate for an efficacy claim is at least one approved checkpoint, an actual protected sample, paired editor trials, repeated transformations and a reproducible report showing a measurable reduction in unauthorized edit success at acceptable visible quality. Until then keep the stable app's protection claim disabled and label this branch experimental.
