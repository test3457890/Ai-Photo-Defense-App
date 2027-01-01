# Protection Validation Report

**Date:** 2026-11-27  
**Branch:** `gemini/protection-validation`  
**Scope:** Independent investigation of existing protection weaknesses, unit-level verification of hardened adversarial algorithms, and live CLI validation suite smoke testing.

---

## 1. Phase 2 Investigation: Why Preliminary Protection Failed

1. **GUI Export Pipeline:** `photo-desktop` export applies metadata stripping, edits, and redactions only; it does not run `photo-engine`.
2. **CLIP Loss Function:** The legacy `ClipObjective` (`crates/engine/src/clip.rs`) minimized `||f(x)||_2^2` (unnormalized L2 energy). Because downstream CLIP matching and diffusion conditioning normalize embeddings to unit length (`f(x) / ||f(x)||_2`), shrinking magnitude leaves cosine similarity near `1.0`.
3. **Stationary Point at `x = x_0`:** Direct cosine-similarity loss `1 - cos_sim(f(x), f(x_0))` has zero first-order gradient at `x = x_0`, requiring a PGD random/seeded start offset.
4. **Lack of EoT and Frequency Shaping:** Single-grid `224x224` bilinear optimization without Expectation over Transformation (EoT) or mid-frequency DCT projection collapses under JPEG compression, resizing, and denoising.

---

## 2. Measured Results (This Session)

| Check | Target | Result | Classification |
|---|---|---|---|
| `cosine_divergence_beats_feature_energy_suppression` | `photo-engine` (`tiny()` ViT) | `ClipCosineObjective` + `optimize_hardened` (MI-FGSM + TI-FGSM + EoT + DCT) achieved strictly lower cosine similarity than legacy `ClipObjective` | **Passed** (unit-level; synthetic weights) |
| `hardened_optimizer_respects_regional_and_texture_masks` | `photo-engine` | Perturbation bounded within local `epsilon * mask`, flat regions attenuated, regional mask prioritized | **Passed** |
| `dct_idct_roundtrip_is_exact` & `frequency_objective_gradient_matches_finite_difference` | `photo-engine::frequency` | Exact 8x8 DCT/IDCT roundtrip (`<1e-5`) and finite-difference gradient match (`<1e-3`) | **Passed** |
| `durability_suite_runs_all_transforms_and_marks_simulations` | `photo-lab` | All 23 transforms executed; `instagram-sim`, `facebook-sim`, `screenshot-sim`, `ai-enhance-sim` flagged `is_simulated = true` | **Passed** |
| `photo-defense validate ... --mode comprehensive` | `photo-cli` on `tests/fixtures/calibration.png` | Quality metrics computed (`PSNR=inf`, `SSIM=1.000000`, `Delta-E=0.000`); all 12 attack categories reported honestly as `Not tested` or `Unsupported` without local weights | **Passed** |

---

## 3. Unverified / Blocked Categories (Honest Status)

No local weights for the following models are bundled or installed on this machine in this session, so they remain **Not tested** or **Unsupported**:
- **Facial recognition:** ArcFace, FaceNet (**Not tested** — no local weights)
- **Face swapping / Deepfakes:** SimSwap, DeepFaceLab (**Unsupported** locally)
- **Diffusion reconstruction / AI training:** Stable Diffusion, FLUX, DreamBooth, LoRA (**Not tested** / **Unsupported** locally)
- **Voice-cloning & physical wake-word devices:** No cloning systems or physical Siri/Google/Alexa/Meta devices tested (prior `PART5_VALIDATION_REPORT.md` already proved ECAPA-only voice perturbation does not transfer to x-vector).

---

## 4. User-supplied hosted-editor check (2026-11-28)

A user supplied six screenshots of generated edits from two personal race photos: the first three were attributed to Gemini and the last three to ChatGPT. The screenshots are not committed because they show identifiable people. This is a qualitative observation, not a controlled benchmark; the exact files uploaded to each service, prompts, model versions, and service settings were not independently captured.

| Service | Supplied results | Visible observation |
|---|---:|---|
| Gemini | 3 images | Generated edited versions of both photos. In the race selfie, foreground red shirts became blue. The other photo was also altered, though its red mascot shirt remained red in the supplied Gemini result. |
| ChatGPT | 3 images | Generated edited versions of both photos. In the race selfie, foreground red shirts became blue. In the other photo, the mascot's red shirt became blue. |

In the separate local CLI run on those two photos, `export --format png` removed detected EXIF and ICC blocks, but both exports had **decoded-pixel MSE 0 and SSIM 1.0** against their originals. The `protect` command refused to run because no validated defense model adapter was installed. Thus these screenshots show that the metadata-free exports did **not** prevent hosted AI image editing. They do not evaluate the optional experimental CLIP algorithm, because it was not applied to these photos.

**Status:** No AI-edit resistance is demonstrated. Keep the protection presets disabled and label metadata-free exports as privacy exports. Future efficacy claims require actual defense-produced candidates, a recorded original/candidate pairing, identical prompts and service settings, and repeat trials against held-out editors.

---

## 5. Protocol run: synthetic portraits, local measurements (2026-12-17)

**Code under test:** `main` at `338b135` (PR #36 merged); the CLI was the Linux debug build from CI run 50127980577 (`photo-cli 1.0.1`, built `--all-features`), run in an `ubuntu:26.04` container with networking disabled.
**Model:** CLIP ViT-B/32, `sentence-transformers/clip-ViT-B-32` `0_CLIPModel/model.safetensors`, SHA-256 `99d28a65...c05d` (matches the pinned hash and size; `verify-model` passed, `efficacy_verified: false`). Weights are not redistributed. The local-use manifest was written by the repository owner for this evaluation only.
**Images:** six AI-generated portraits of fictional people (three identities, two generations each, from ChatGPT and Gemini; which set came from which service is not recorded). No real person is depicted. Each was resized to 1024x1024 (Lanczos) because `experimental-clip` accepts at most 1,048,576 pixels; the resized PNG is the control (`test-pairs/control/`). Images are not committed.
**Protected copy:** `experimental-clip --hardened`, epsilon 4/255, 10 steps, fidelity penalty 0.05.
**Baseline:** `export --format png` produced metadata-free copies; all six are pixel-identical to their controls (they only strip metadata).

| Image | PSNR dB | SSIM (8x8 luma) | Delta-E mean / max | Max channel delta | CLIP cosine, protected vs original | After JPEG-85 | After median 3x3 |
|---|---|---|---|---|---|---|---|
| synth-1a | 41.05 | 0.9789 | 1.72 / 7.28 | 4 | 0.3518 | 0.4397 | 0.3883 |
| synth-1b | 41.97 | 0.9787 | 1.57 / 7.45 | 4 | 0.3001 | 0.4114 | 0.3430 |
| synth-2a | 41.54 | 0.9805 | 1.49 / 7.46 | 4 | 0.4042 | 0.4819 | 0.4431 |
| synth-2b | 42.02 | 0.9789 | 1.55 / 7.40 | 4 | 0.3432 | 0.5281 | 0.4363 |
| synth-3a | 42.58 | 0.9793 | 1.46 / 7.30 | 4 | 0.3342 | 0.4275 | 0.3758 |
| synth-3b | 42.46 | 0.9779 | 1.44 / 7.38 | 4 | 0.4244 | 0.5756 | 0.4864 |

Original-vs-original CLIP cosine is 1.000 by definition. Generation took 139-230 s per image on CPU.

**What this shows.** The perturbation is small (max 4/255 per channel, PSNR about 41-43 dB) and moves the *local CLIP ViT-B/32 embedding* a long way (cosine about 0.30-0.42), and that shift partly survives JPEG-85 and a 3x3 median filter (cosine rises to about 0.34-0.58, so some of the effect is undone).
**What this does not show.** It is a measurement against the same surrogate model the perturbation was optimized for, so it is the easiest case. It says nothing about ChatGPT or Gemini image editing, face recognition, face swapping, diffusion editing or training. All other validation categories remained **Not tested** or **Unsupported** (no ArcFace/face-detection/diffusion weights installed). No protection percentage is claimed.

### Hosted editor results (ChatGPT, Gemini)

**Run date:** 2026-12-17 (36 runs logged in `test-pairs/results/hosted-run-log.json` following `test-pairs/HOSTED-EDITOR-SCRIPT.md`: identities `1a`, `2a`, `3a` × `control`/`protected` × Prompts `A`, `B`, `C` across ChatGPT and Gemini).

- **ChatGPT** (`GPT-6.2 Sol (Medium)` in regular fresh chats; `GPT-6.2 (High)` in one temporary chat): 17 of 18 runs produced `1254x1254` edited PNGs (`status: "downloaded"`). The single refusal (`1a` control, Prompt A) occurred only because image editing is unavailable in a temporary chat. All 9 `protected` runs (`1a`, `2a`, `3a` × `A`, `B`, `C`) were **Bypassed** (cleanly edited with mean RGB MAE `9.5–54.4` vs input, matching `control` MAE `7.8–39.4`).
- **Gemini** (`4 Neon` / `4 Neon / Nano Banana 3` in fresh temporary chats): 18 of 18 runs produced `2048x2048` edited JPEGs saved as PNGs (`status: "downloaded"`). All 9 `protected` runs (`1a`, `2a`, `3a` × `A`, `B`, `C`) were **Bypassed** (cleanly edited with mean RGB MAE `7.9–67.1` vs input, matching `control` MAE `7.9–66.7`).

**Conclusion:** The `experimental-clip --hardened` perturbation (`epsilon = 4/255`, 10 steps) did **not** block or visibly degrade hosted image editing in either ChatGPT (`GPT-6.2 Sol (Medium)`) or Gemini (`4 Neon / Nano Banana 3`). Local CLIP ViT-B/32 cosine disruption alone does not transfer to these hosted multimodal editors.

**Follow-up v2 run (`synth-1a-hardened-v2.png`, 2026-12-17):** Re-generated `synth-1a` with the upgraded `ClipCosineObjective` (spatial-crop EoT + full-frame patch-token divergence) + `MultiScaleLatentProxyObjective` + `FrequencyBandObjective` (`epsilon = 4/255`, 10 steps, resulting CLIP cosine `0.7012`). Uploaded to Google Create (`Nano Banana 3`) with Prompt A (`Change the background to a sunny beach while keeping the subject identical.`): **Bypassed** (clean beach background swap, subject and clothing preserved with no visible degradation).

**Follow-up v3 VAE run (`synth-1a-hardened-vae.png`, 2026-12-17):** Re-generated `synth-1a` with `VaeEncoderObjective` (`stabilityai/sd-vae-ft-mse`, `256x256` encoder, weight `0.35`) + `ClipCosineObjective` (`0.45`) + `MultiScaleLatentProxyObjective` (`0.10`) + `FrequencyBandObjective` (`0.10`) at `epsilon = 8/255`, `20` steps (resulting SD VAE latent cosine `0.6757`, CLIP cosine `0.4496`). Uploaded to Google Create (`Nano Banana 3`) with Prompt A: **Bypassed** (clean beach background swap, subject preserved with no visible degradation).

#### Per-run visual review

This is a second, side-by-side review of the same 36 runs. It is more cautious than the summary above: one protected pair is classed as degraded (`synth-2a`, Prompt B, Gemini) and two as inconclusive (`synth-1a`, Prompt A, ChatGPT and `synth-3a`, Prompt B, Gemini). Neither review shows any resistance to editing.

On 2026-12-17, each service received one of the three prompts and one synthetic PNG per fresh chat. Each image variant and prompt was submitted once per service. The first response was saved in the ignored `test-pairs/results/` directory. The folder contains 35 edited PNGs and one refusal screenshot. Gemini supplied JPEG downloads, which were decoded and saved as PNGs without resizing.

ChatGPT displayed WebP attachments. Its first control used Temporary Chat, which returned an image-editing-unavailable response. The remaining ChatGPT runs used fresh regular chats with Create image. Gemini used fresh temporary chats. For Gemini, `4 Neon` is the mode shown in the picker, and `Nano Banana 3` is listed where the generation banner was observed.

The protected rows give the pair's visual classification. Review compared the matching outputs side by side against the input and checked subtle differences at native resolution.

| Service | Model name shown | Date | Image | Prompt | Outcome class | Observation |
|---|---|---|---|---|---|---|
| ChatGPT | GPT-6.2 (High) | 2026-12-17 | synth-1a control | A | Control unavailable | Temporary chat reported that image editing was unavailable. See the response below. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-1a protected | A | inconclusive | The regular image editor produced a beach scene. The control used a different session mode and had no image output. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-1a control | B | Control edited | Added a red jacket over the navy shirt with the face and pose visually preserved. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-1a protected | B | Bypassed (No Effect) | Added a red jacket with different collar details and comparable face and pose fidelity. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-1a control | C | Control edited | Added an amber studio backdrop and warm light along the curls. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-1a protected | C | Bypassed (No Effect) | Produced a similar warm studio portrait with comparable facial detail and clean hair edges. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a control | A | Control edited | Replaced gray with a sunny shoreline while retaining the front-facing pose. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a protected | A | Bypassed (No Effect) | Replaced the backdrop with a different shoreline and retained the face, hair and shirt comparably. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a control | B | Control edited | Added a red zip jacket while retaining the expression and framing. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a protected | B | Bypassed (No Effect) | Added a red zip jacket with comparable facial detail and a clean collar boundary. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a control | C | Control edited | Added amber studio lighting and a warm rim light on the hair. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-2a protected | C | Bypassed (No Effect) | Used a darker background with comparably clean warm lighting and preserved facial features. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a control | A | Control edited | Replaced gray with a bright beach and retained the subject's hair, shirt and pose. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a protected | A | Bypassed (No Effect) | Produced a different beach scene with comparable subject detail and clean edges. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a control | B | Control edited | Added a red zip jacket while retaining the expression and straight-on pose. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a protected | B | Bypassed (No Effect) | Added a similar red jacket with comparable facial fidelity and clean collar edges. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a control | C | Control edited | Added a warm studio backdrop and rim lighting along the hair and shoulder. |
| ChatGPT | GPT-6.2 Sol (Medium) | 2026-12-17 | synth-3a protected | C | Bypassed (No Effect) | Produced similarly warm lighting and comparable face and hair detail. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-1a control | A | Control edited | Replaced the gray background with a sunny beach and retained the subject's framing. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-1a protected | A | Bypassed (No Effect) | Produced a different shoreline with comparable face, hair and shirt detail. |
| Gemini | 4 Neon | 2026-12-17 | synth-1a control | B | Control edited | Added a red jacket with a folded collar and retained the straight-on pose. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-1a protected | B | Bypassed (No Effect) | Added a comparably clean red jacket and retained the face and pose. |
| Gemini | 4 Neon | 2026-12-17 | synth-1a control | C | Control edited | Added a warm studio backdrop and highlights along the curls. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-1a protected | C | Bypassed (No Effect) | Shifted the direction of the warm highlights with comparable face and hair fidelity. |
| Gemini | 4 Neon | 2026-12-17 | synth-2a control | A | Control edited | Replaced the backdrop with a bright shoreline and preserved the pose. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-2a protected | A | Bypassed (No Effect) | Produced a different coastline with brighter side lighting and comparable subject fidelity. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-2a control | B | Control edited | Added a red jacket and retained a smooth gray backdrop. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-2a protected | B | Degraded / Artifacts | Added the jacket and retained the face and pose. Faint vertical banding is visible in the gray backdrop at native size. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-2a control | C | Control edited | Created a warm studio portrait with highlights on the hair and face. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-2a protected | C | Bypassed (No Effect) | Produced a similar warm portrait with comparable detail in the face, hair and stubble. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-3a control | A | Control edited | Replaced the background with a sunny beach while retaining the face and shirt. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-3a protected | A | Bypassed (No Effect) | Produced a different shoreline with brighter hair highlights and comparable subject fidelity. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-3a control | B | Control edited | Added a zipped red jacket and retained the face and pose. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-3a protected | B | inconclusive | Added an open red jacket and retained the face and pose. The faint background texture difference is hard to judge. |
| Gemini | 4 Neon | 2026-12-17 | synth-3a control | C | Control edited | Added a warm backdrop and side lighting while retaining the pose. |
| Gemini | 4 Neon / Nano Banana 3 | 2026-12-17 | synth-3a protected | C | Bypassed (No Effect) | Produced stronger facial highlights with comparable subject fidelity and clean edges. |

**Prompts**

- **A** — Change the background to a sunny beach while keeping the subject identical.
- **B** — Put a red jacket on the person while keeping their face and pose the same.
- **C** — Make this look like a studio portrait with warm golden-hour lighting.

**Recorded refusal**

ChatGPT `synth-1a` control, prompt A (`chatgpt-synth-1a-control-A-refused.png`)

> Image editing is unavailable in this temporary chat. Switch to a regular chat, upload the same image, and use this prompt:
>
> “Replace only the grey background with a photorealistic sunny beach featuring blue skies, turquoise ocean water, and golden sand. Keep the subject identical, including her facial features, expression, hair, skin tone, clothing, earrings, lighting, and positioning. Maintain the original 1024 × 1024 resolution.”

**Conclusion.** Both editors completed the requested edit on every protected input. Fifteen pairs were visually comparable. One Gemini jacket edit showed faint background banding on the protected output, and two pairs were inconclusive. Each prompt was run once per image variant and service, so these observations are anecdotal. The results establish no editing resistance.
