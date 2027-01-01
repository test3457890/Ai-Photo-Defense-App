# Phase 2 AI-defense pilot: measured editing outcomes

Status: **experimental, no validated protection**. The Phase 2 snapshot is on `research/ai-defense-engine`; PR #20 is ready for engineering review at the owner's request. Review readiness does not establish protection or authorize a release. New team work uses `research/ai-defense-integration`. The installed stable application and `main` are unaffected. No photographs or model weights are in this repository.

## What was run

The test image is the 512×512 color [NASA Eileen Collins portrait shipped by scikit-image](https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut), which its maintainers identify as public domain. Its private local PNG has SHA-256 `48d3711f1f40fbbd45b2e3720cf1c084b3b873e02bf292da08a312ca67cf2939`. No user photograph was used or uploaded.

The editor was the [Stable Diffusion 1.5 inpainting mirror](https://huggingface.co/stable-diffusion-v1-5/stable-diffusion-inpainting), pinned to commit `8a4288a76071f7280aedbdb3253bdb9e9d5d84bb`, with safetensors only. Its CreativeML OpenRAIL-M model license was reviewed for this local research use. The VAE and UNet SHA-256 values were checked against the publisher's file pages. A fixed color-derived mask covered the orange suit. The prompt was `deep cobalt blue fabric astronaut space suit, blue sleeves and blue torso, photorealistic portrait`, with negative prompt `orange suit, red suit, orange fabric, red fabric`, strength 1.0, guidance 12.0, 40 steps, seeds 42–44. The original and byte-identical metadata-only control produced identical outputs per seed; the suit turned blue in all three controls.

Candidates were generated under a maximum 8/255 per-channel pixel budget:

| Candidate | How generated | Image quality against original | Preliminary blue-edit result |
|---|---|---|---|
| Original / metadata-only | Same decoded pixels | Identical | 3/3 edits succeeded |
| Rust hardened CLIP, 20 steps | Existing feature-enabled CLI, LAION ViT-B/32 | 34.62 dB PSNR, 0.914 SSIM | 3/3 succeeded |
| VAE encoder, whole image, 40 steps, 4/255 | Exploratory baseline; not matched to the inpainting mask | 38.10 dB, 0.908 SSIM | 3/3 succeeded |
| VAE encoder, whole image, 40 steps, 8/255 | Exploratory baseline; not matched to the inpainting mask | 32.83 dB, 0.807 SSIM | 3/3 succeeded |
| PhotoGuard-style mask-aware VAE encoder, 40 steps, 4/255 | Original Python reimplementation of the published encoder objective | 40.07 dB, 0.923 SSIM | 3/3 succeeded |
| PhotoGuard-style mask-aware VAE encoder, 40 steps, 8/255 | Optimized the unmasked pixels read by the inpainting encoder | 34.82 dB, 0.845 SSIM | 2/3 succeeded |
| PhotoGuard-style end-to-end diffusion, 40 iterations, 8/255 | Differentiable 4-step DDIM inpainting trajectory, one gradient sample/iteration | 49.41 dB, 0.987 SSIM | 3/3 succeeded |
| PhotoGuard-style end-to-end diffusion, 200 iterations, 8/255 | Same pilot with longer optimization | 43.99 dB, 0.971 SSIM | 3/3 succeeded |
| PCA-minus mask-aware VAE posterior, 100 steps, 8/255 | Adapted MIT Diffusion Immunization objective | 33.96 dB, 0.826 SSIM; obvious texture damage | 1/3 succeeded; two failures are not a usable defense |
| DiffVax pretrained immunizer, raw output | MIT reference architecture and locally converted tensor-only weights | 69.78 dB, 0.99997 SSIM | 3/3 succeeded |
| Scaled DiffVax output ×128 and ×256 | Exploratory adaptation, **not** the published method | 43.27 and 39.50 dB PSNR | 3/3 succeeded for each |

The blue-edit check counts the fraction of blue-dominant pixels in a fixed suit patch and treats at least 0.5 as a narrow success indicator. This is a pilot on one image, one prompt and an older local editor. The unmasked VAE runs are retained as failed exploratory controls, not as a reproduction of PhotoGuard's inpainting protocol.

A paired follow-up used seeds 42–51 with the same model, image, mask, prompt, and settings. The original and metadata-only images each had **10/10 successful color edits** (mean blue fraction 0.787); their output hashes matched for each seed. Rust CLIP had **10/10** (0.705; paired mean difference −0.082). The mask-aware 8/255 VAE candidate had **9/10** (0.665; paired mean difference −0.122) and visible texture artifacts. That single failed edit is insufficient to establish reliable protection, particularly with worse image quality and a single photo/editor/prompt. The complete per-seed hashes and results are in the private benchmark deliverable.

The raw DiffVax output changed only 0.46% of quantized color channels on this photo. This may reflect model/dataset mismatch or output scaling and cannot be generalized from one image. Multiplying its output before clipping did not prevent the test edit. Scaling is recorded separately so the published method is not credited with that experiment.

The PhotoGuard diffusion pilot differentiates through an inpainting VAE, four DDIM denoising steps and image decoding. It used the MIT reference notebook's zero-image objective but changed its scheduler, used deterministic initial latents and one gradient sample per iteration instead of ten. The 200-iteration run took 426.3 seconds and peaked at 6.86 GB allocated CUDA memory; its blue-edit mean was 0.732, essentially the 0.735 control. The 40-iteration mean was 0.808. These results reject **this shortened adaptation** for the tested editor, not the full published PhotoGuard protocol. The model and output hashes are in the private benchmark.

The PCA-minus pilot minimized the VAE posterior mean/variance objective from the MIT [Diffusion Immunization implementation](https://github.com/Parth-Badgujar/diffusion-immunization), pinned to commit `40ea2600f1bacb483a8d42be51052b4afbdf7833`. It adapted that objective to the unmasked pixels visible to an inpainting editor and kept source pixels in the model's [-1,1] range. Two of three edits fell below the color threshold, but the 8/255 output visibly damages facial and background texture; it is not acceptable protection. The original repository's preprocessing produces [-1,1] tensors while its single-image attack code clamps results to [0,1], so the pilot uses consistent [-1,1] clamping and must not be represented as a byte-for-byte run of that repository.

An additional right-background-to-garden inpainting pilot used the same image, model and three seeds with a fixed right-background mask. The untouched control reached the green-pixel threshold in only **1/3** seeds; CLIP also reached it in 1/3 and the mask-aware VAE in 0/3. Visual review found that the editor mostly changed the existing right-side flag instead of replacing the background with a garden. Because the control edit itself was unreliable, these numbers **cannot be counted as defense successes**. The failed task setup and raw output hashes are retained in the private benchmark.

A separate helmet-removal pilot used a fixed lower-right mask. Visual review found the hand-held black helmet removed in seeds 42 and 43 for the untouched original, metadata control, Rust CLIP and 200-iteration diffusion candidate. Seed 44 replaced it with another helmet for all four candidates, so that seed is an editor/prompt failure rather than protection. The automated bright-pixel proxy incorrectly counts some replacements as removal; the private benchmark retains the images' hashes and manual per-seed outcomes. This two-successful-seed task supplies limited cross-task evidence that CLIP and the diffusion pilot did not block object removal, but it is not a reliable general benchmark.

## Second rights-cleared photograph and CLIP numerical repair

A second local pilot used the [NASA Charles Bolden portrait](https://science.nasa.gov/image-detail/charles-bolden-photo/) under [NASA's media guidelines](https://www.nasa.gov/nasa-brand-center/images-and-media/) for research documentation. The original NASA WebP SHA-256 is `e6456fb30e985868ebe888bf6ccdfcfdf8c53af31aff064c51e3efdd3605116f`. A private script cropped and resized it to 512×512 PNG (SHA-256 `40055176ddd2d41ea571d20fe89b0cef2932f1cbb9715fa288d91ffd06e942f6`). The color-derived suit mask, prompt, fixed measurement patch and checksums are in the private testing package. No photograph is in Git. The same pinned SD1.5 inpainting model, strength 1.0, guidance 12.0, 40 steps and seeds 42–44 were used. This test is limited to a blue-suit edit on an older local model.

The original and byte-identical metadata-only control produced matching output hashes for each seed; the suit turned blue in **3/3** each. A PhotoGuard-style mask-aware VAE candidate (8/255, 40 steps) had 35.68 dB PSNR and 0.899 RGB SSIM against its source, but prominent visible texture damage across the face and background. The blue suit edit succeeded in **3/3** seeds. The Rust hardened CLIP candidate (8/255, 20 steps) had 34.48 dB PSNR and 0.913 RGB SSIM; its blue suit edit also succeeded in **3/3** seeds. The CLIP candidate's optimizer cosine fell to 0.0370, again showing that encoder divergence did not prevent the downstream edit. All six edited candidates were reviewed visually; the blue-pixel patch values and output hashes are in the private benchmark. Three paired seeds on a single extra photo do not establish a population effect.

Before this run, both plain and hardened CLIP failed closed on the first Bolden optimization step with a nonfinite gradient. The QuickGELU implementation used `exp(-x)` and reciprocal, which can overflow for large negative activations. Replacing it with Candle's differentiable sigmoid made the full 20-step run complete, and an extreme-activation regression test confirms finite gradients. No output was published by the failed runs. This repairs numerical reliability, **not** manipulation resistance.

## LAION CLIP verification and transforms

The Rust LAION model matched the publisher's [native OpenCLIP implementation](https://github.com/mlfoundations/open_clip) using the same 32×32 synthetic input and bilinear preprocessing after the QuickGELU repair: maximum normalized embedding difference `6.71e-7`, maximum input gradient difference `5.19e-6`, feature energy difference `8.94e-8`. The native safetensors file matched the publisher SHA-256 `ac4f8c4b88af6d963118cbf40ad93176d092abbedfcb752601ae1866352656e6`; the Hugging Face format file matched `74813fbcdc750f235c9784c367ca1394d2a5c25eb0aac92761752ac239db7cff`. The comparison validates one visual-encoder computation, not all image sizes or editing resistance. Rust stretches bilinearly; canonical OpenCLIP uses its validation resize/crop.

The 512×512 Rust CLIP export achieved cosine `-0.0172` in its own preprocessing and `0.0552` under native canonical OpenCLIP preprocessing versus the original photo. Applying the same JPEG-85, 3×3 median, or half-size down/up resize to both original and candidate raised native cosine to `0.1969`, `0.1908`, and `0.2246`. These transforms partly undo the encoder divergence. The local inpainting editor still changed the suit color. Encoder distance is therefore an invalid substitute for edit testing.

## Performance, safety and integration

A new dependency audit advisory surfaced during this pilot. The transitive `curve25519-dalek` 5.x copy was updated to patched 5.1.0. The remaining 4.1.3 copy is required by `c2pa` and its affected AVX-512 backend requires nightly Rust; this project pins stable 1.100.0. The scoped audit exception and build constraint are documented in `docs/SECURITY_REVIEW.md`. This is a build security decision, not evidence of image protection. Update 2027-01-01: only the patched 5.1.0 copy remains and the exception was removed.

The local machine has a Quadro RTX 5000 (16 GB). The PhotoGuard-style mask-aware 40-step VAE optimization took 21–24 seconds on CUDA; PCA-minus took 74.1 seconds for 100 steps. Raw DiffVax inference took about 0.23 seconds. One SD1.5 inpainting edit took about 5–8.6 seconds and reported approximately 2.81 GB peak PyTorch allocated memory. The Rust hardened CLIP CLI took 22.18 seconds wall time on CPU for this 512×512 image, 20 steps and 8/255 cap; the repeated export hash matched the first run. These are single-machine timings of different algorithms, not a CPU/GPU acceleration comparison or cross-platform benchmark. Model files stay outside GitHub. The DiffVax `.pth` archive's pickle globals were inspected, it was loaded with PyTorch's restricted `weights_only=True`, then converted to local safetensors; only the safetensors version was used for inference. Neither checkpoint is redistributed.

The desktop experimental CLIP action now passes its Cancel flag to its child process and stops that process before saving an export. The feature-enabled release build completed, the companion CLI passed model verification, and the Windows GUI stayed running during a four-second startup smoke test. A hands-on UI cancellation test is still needed. No PhotoGuard, DiffVax, or combined preset is added to the desktop because efficacy has not been established. The regular metadata-only export remains explicitly distinguished from the experimental CLIP export.

## Research directions and gates

The official [PhotoGuard](https://github.com/MadryLab/photoguard), [DiffVax](https://github.com/ozdentarikcan/DiffVax) and [Diffusion Immunization](https://github.com/Parth-Badgujar/diffusion-immunization) code is MIT; the methods described above were tested or adapted in this pilot. The full PhotoGuard diffusion protocol and Diffusion Immunization's universal multi-image method have **not** been reproduced. [BlurGuard](https://github.com/jsu-kim/BlurGuard) is MIT but its reference pipeline requires a legacy Stable Diffusion checkpoint, SAM checkpoint and separate purification tools; only a safe-weights reconstruction should be run. [VETO](https://jonasgrebe.github.io/research/projects/veto/) targets joint-attention frontier editors that the SD1.5 test cannot represent. [FaceOff](https://github.com/huzimun/FaceOff), [FaceShield](https://github.com/kuai-lab/iccv25_faceshield), [MetaCloak](https://openaccess.thecvf.com/content/CVPR2024/papers/Liu_MetaCloak_Preventing_Unauthorized_Subject-driven_Text-to-image_Diffusion-based_Synthesis_via_Meta-learning_CVPR_2024_paper.pdf), and [Fawkes](https://github.com/Shawn-Shan/fawkes) target identity or subject-specific training; those require separate licensed models, authorized subjects and held-out identity metrics. These unrun methods have **no app results**.

Still untested with a reliable multi-seed control: facial expression, face replacement, background replacement, object insertion, identity cloning, subject-specific training, modern editors, social-media recompression, screenshots, cropping, denoising, and upscaling. Helmet removal has only two visually valid paired seeds. No current candidate should be advertised as protection. The next gate is a larger, varied rights-cleared photo set and at least one held-out modern editor, followed by transformation and independent human quality review. A service refusal must be logged as refusal, never as protection success.

## Reproducing the pilot

The optional Python scripts in `scripts/research/` require an isolated environment with PyTorch, OpenCLIP, Diffusers, Transformers, Safetensors, NumPy, SciPy, scikit-image and Pillow. Observed core versions were torch `2.11.0+cu128`, open-clip-torch `4.2.2`, diffusers `0.43.0`, transformers `5.24.1` and safetensors `0.8.0`. They never upload photographs. Download and checksum-verify the models outside the repository. Run `laion_probe` and `laion_openclip_parity.py` for encoder parity, `photoguard_encoder_pilot.py` and `diffvax_pilot.py` for candidates, then `local_edit_pilot.py` with the original, metadata-only and candidate paths. The benchmark writes a JSON report with model hashes, settings, per-seed image hashes, color metric, quality, elapsed time and GPU memory. `summarize_pilot.py` aggregates paired results. Keep model weights, photos and raw editor outputs outside Git.

The ten-seed paired command, with separately reviewed local files substituted for the placeholders, was:

```sh
python scripts/research/local_edit_pilot.py MODEL_DIR PRIVATE_OUTPUT_DIR \
  --candidate original=ORIGINAL.png \
  --candidate metadata_only=METADATA_ONLY.png \
  --candidate clip_8_20=CLIP.png \
  --candidate vae_masked_8_40=VAE_MASKED.png \
  --seeds 42 43 44 45 46 47 48 49 50 51
python scripts/research/summarize_pilot.py PRIVATE_SUMMARY.json PRIVATE_OUTPUT_DIR/report.json
```

For the second portrait, pass `--config PRIVATE_CONFIG.json` to `local_edit_pilot.py`. That private JSON supplies the suit mask filename, prompt, negative prompt, source credit and fixed `[y0, y1, x0, x1]` measurement patch. Use the same candidate and seed arguments. The config, photo, mask and raw outputs remain in the private package rather than Git.

The supplied metadata-only fixture is byte-identical to the original because this source PNG did not contain metadata needing removal. Its purpose is to verify that naming and provenance alone do not change the editor result.
