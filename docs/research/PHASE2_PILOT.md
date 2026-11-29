# Phase 2 AI-defense pilot: measured editing outcomes

Status: **experimental, no validated protection**. This research stays on `research/ai-defense-engine`; PR #20 remains draft. The installed stable application and `main` are unaffected. No photographs or model weights are in this repository.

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
| DiffVax pretrained immunizer, raw output | MIT reference architecture and locally converted tensor-only weights | 69.78 dB, 0.99997 SSIM | 3/3 succeeded |
| Scaled DiffVax output ×128 and ×256 | Exploratory adaptation, **not** the published method | 43.27 and 39.50 dB PSNR | 3/3 succeeded for each |

The blue-edit check counts the fraction of blue-dominant pixels in a fixed suit patch and treats at least 0.5 as a narrow success indicator. This is a pilot on one image, one prompt and an older local editor. The unmasked VAE runs are retained as failed exploratory controls, not as a reproduction of PhotoGuard's inpainting protocol.

A paired follow-up used seeds 42–51 with the same model, image, mask, prompt, and settings. The original and metadata-only images each had **10/10 successful color edits** (mean blue fraction 0.787); their output hashes matched for each seed. Rust CLIP had **10/10** (0.705; paired mean difference −0.082). The mask-aware 8/255 VAE candidate had **9/10** (0.665; paired mean difference −0.122) and visible texture artifacts. That single failed edit is insufficient to establish reliable protection, particularly with worse image quality and a single photo/editor/prompt. The complete per-seed hashes and results are in the private benchmark deliverable.

The raw DiffVax output changed only 0.46% of quantized color channels on this photo. This may reflect model/dataset mismatch or output scaling and cannot be generalized from one image. Multiplying its output before clipping did not prevent the test edit. Scaling is recorded separately so the published method is not credited with that experiment.

An additional right-background-to-garden inpainting pilot used the same image, model and three seeds with a fixed right-background mask. The untouched control reached the green-pixel threshold in only **1/3** seeds; CLIP also reached it in 1/3 and the mask-aware VAE in 0/3. Visual review found that the editor mostly changed the existing right-side flag instead of replacing the background with a garden. Because the control edit itself was unreliable, these numbers **cannot be counted as defense successes**. The failed task setup and raw output hashes are retained in the private benchmark.

## LAION CLIP verification and transforms

The Rust LAION model matched the publisher's [native OpenCLIP implementation](https://github.com/mlfoundations/open_clip) using the same 32×32 synthetic input and bilinear preprocessing: maximum normalized embedding difference `6.71e-7`, maximum input gradient difference `5.06e-6`, feature energy difference `8.94e-8`. The native safetensors file matched the publisher SHA-256 `ac4f8c4b88af6d963118cbf40ad93176d092abbedfcb752601ae1866352656e6`; the Hugging Face format file matched `74813fbcdc750f235c9784c367ca1394d2a5c25eb0aac92761752ac239db7cff`. The comparison validates one visual-encoder computation, not all image sizes or editing resistance. Rust stretches bilinearly; canonical OpenCLIP uses its validation resize/crop.

The 512×512 Rust CLIP export achieved cosine `-0.0172` in its own preprocessing and `0.0552` under native canonical OpenCLIP preprocessing versus the original photo. Applying the same JPEG-85, 3×3 median, or half-size down/up resize to both original and candidate raised native cosine to `0.1969`, `0.1908`, and `0.2246`. These transforms partly undo the encoder divergence. The local inpainting editor still changed the suit color. Encoder distance is therefore an invalid substitute for edit testing.

## Performance, safety and integration

The local machine has a Quadro RTX 5000 (16 GB). The PhotoGuard-style mask-aware 40-step VAE optimization took 21–24 seconds on CUDA. Raw DiffVax inference took about 0.23 seconds. One SD1.5 inpainting edit took about 5–8.6 seconds and reported approximately 2.81 GB peak PyTorch allocated memory. The Rust hardened CLIP CLI took 22.18 seconds wall time on CPU for this 512×512 image, 20 steps and 8/255 cap; the repeated export hash matched the first run. These are single-machine timings of different algorithms, not a CPU/GPU acceleration comparison or cross-platform benchmark. Model files stay outside GitHub. The DiffVax `.pth` archive's pickle globals were inspected, it was loaded with PyTorch's restricted `weights_only=True`, then converted to local safetensors; only the safetensors version was used for inference. Neither checkpoint is redistributed.

The desktop experimental CLIP action now passes its Cancel flag to its child process and stops that process before saving an export. The feature-enabled release build completed, the companion CLI passed model verification, and the Windows GUI stayed running during a four-second startup smoke test. A hands-on UI cancellation test is still needed. No PhotoGuard, DiffVax, or combined preset is added to the desktop because efficacy has not been established. The regular metadata-only export remains explicitly distinguished from the experimental CLIP export.

## Research directions and gates

The official [PhotoGuard](https://github.com/MadryLab/photoguard) and [DiffVax](https://github.com/ozdentarikcan/DiffVax) code is MIT; their relevant encoder and feed-forward methods were tested here. [BlurGuard](https://github.com/jsu-kim/BlurGuard) is MIT but its reference pipeline requires a legacy Stable Diffusion checkpoint, SAM checkpoint and separate purification tools; only a safe-weights reconstruction should be run. [VETO](https://jonasgrebe.github.io/research/projects/veto/) targets joint-attention frontier editors that the SD1.5 test cannot represent. [FaceOff](https://github.com/huzimun/FaceOff), [FaceShield](https://github.com/kuai-lab/iccv25_faceshield), [MetaCloak](https://openaccess.thecvf.com/content/CVPR2024/papers/Liu_MetaCloak_Preventing_Unauthorized_Subject-driven_Text-to-image_Diffusion-based_Synthesis_via_Meta-learning_CVPR_2024_paper.pdf), and [Fawkes](https://github.com/Shawn-Shan/fawkes) target identity or subject-specific training; those require separate licensed models, authorized subjects and held-out identity metrics. [Diffusion Immunization](https://github.com/Parth-Badgujar/diffusion-immunization) supplies VAE and universal-perturbation baselines; code and dependent model licenses still need individual review. These unrun methods have **no app results**.

Still untested with a working control: facial expression, face replacement, background replacement, object removal/insertion, identity cloning, subject-specific training, modern editors, social-media recompression, screenshots, cropping, denoising, and upscaling. No current candidate should be advertised as protection. The next gate is paired editing and quality trials on multiple rights-cleared photos and at least one held-out modern editor, followed by transformation and independent human quality review. A service refusal must be logged as refusal, never as protection success.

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

The supplied metadata-only fixture is byte-identical to the original because this source PNG did not contain metadata needing removal. Its purpose is to verify that naming and provenance alone do not change the editor result.
