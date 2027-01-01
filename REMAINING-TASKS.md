# Remaining Tasks

**Date:** 2026-11-27  
**Branch:** `gemini/protection-validation`

## High Priority
1. **Real-Model Benchmarks (CLIP + UltraFace):** Run `photo-defense experimental-clip --hardened` and `photo-defense validate` on real consented portraits and public-domain photos with local CLIP ViT-B/32 `.safetensors` and UltraFace `.onnx` weights to record empirical cosine-similarity and face-detection survival tables.
2. **Face Recognition & Diffusion VAE Objectives:** Evaluate MIT/Apache-2.0-compatible face recognition (e.g., FaceNet/InceptionResnetV1 or commercial-safe ONNX) and a differentiable VAE encoder surrogate (PhotoGuard-style) for `photo-engine` and `photo-lab::validation`.
3. **DONE (2026-12-17): Side-by-Side Comparison Controls in Validation Center:** Added `Original` | `Protected / Candidate` | `Amplified Difference (10x / 20x)` visual comparison directly inside Technical > Defense Lab > Validation Center (`crates/desktop/src/app.rs`, `views.rs`), with max channel delta readout and unit test.
4. **DONE (2026-12-17): Windows One-Click Installer & Updater (`Install-AI-Photo-Defense.cmd`):** Added hybrid `.cmd` + PowerShell installer/updater supporting `--update`, `--check-install`, `--no-launch`, SHA-256 verification, short `CARGO_TARGET_DIR` release build, data/models preservation, and windowless Start Menu + Desktop shortcuts pointing directly to `photo-desktop.exe`.

## Medium Priority
5. **GPU Acceleration (Optional):** Evaluate optional `candle-core` CUDA / `ort` DirectML feature for the Quadro RTX 5000 while preserving CPU fallback.
6. **DONE (2026-12-17): Video/Audio Manual Correction UI:** Wired optional frame index + `x,y,w,h` manual box override inputs (`apply_manual_box_override`) alongside `summarize_track` warnings in `photo-desktop`.
7. **Cross-Platform Runtime Testing:** Run desktop GUI and media/validation smoke tests on Linux and macOS (currently verified on Windows 10 x64).

## Handoff Notes for Claude + ChatGPT/Gemini Image-Edit Testing
- **Claude on-device:** Run `Install-AI-Photo-Defense.cmd --update --no-launch` to verify the full release build and shortcut launch, then visually verify the Validation Center Side-by-Side / 10x / 20x diff panel and Video manual box override inputs.
- **ChatGPT & Gemini image-generation/editing testing:** Export protected images from `photo-cli` / `photo-desktop` (with `--hardened` once CLIP weights are placed in `models/`) and test whether hosted image-edit models alter or preserve protected portraits, recording empirical results honestly in `PROTECTION-VALIDATION-REPORT.md`.

## Handoff Notes for Next AI Session (Updated 2026-12-17)
- **Merged in PR #39:**
  - `crates/engine/src/latent_proxy.rs`: `MultiScaleLatentProxyObjective` (1x/2x/4x directional + Laplacian pyramid divergence).
  - `crates/engine/src/clip.rs`: `ClipCosineObjective` upgraded with precomputed spatial-crop EoT grids and full-frame patch-token cosine divergence.
  - `crates/engine/src/vae.rs`: `VaeEncoderObjective` (differentiable Diffusers SD 1.5 / SDXL `AutoencoderKL` `encoder.*` surrogate via Candle autodiff).
  - `crates/cli/src/main.rs`: `--vae-model` and `--vae-manifest` flags on `photo-cli experimental-clip --hardened`.
- **Local environment notes (Windows 11 + Docker/WSL2):**
  - Windows Smart App Control (`VerifiedAndReputablePolicyState = 1`) blocks local Cargo `build_script_build.exe` (`os error 4551`). Run Rust builds/tests via Docker (`rust:1.100.0` with `apd-cargo-cache` and `apd-target-linux` volumes) or CI.
  - Local `models/` contains `clip-vit-b-32.safetensors` + manifest and `sd-vae-ft-mse.safetensors` (`stabilityai/sd-vae-ft-mse`) + manifest (both gitignored).
- **Empirical status & next technical steps:**
  - All 36 initial ChatGPT/Gemini runs, `synth-1a-hardened-v2.png` (CLIP+proxy, `eps=4`), and `synth-1a-hardened-vae.png` (CLIP+SD1.5-VAE, `eps=8`, 20 steps) were **Bypassed** by Nano Banana 3 / GPT-6.2 Sol.
  - Next experiments to test transferability: (1) targeted PhotoGuard-style fixed-target latent clamping (pushing VAE/vision latents toward a constant gray/noise target rather than cosine divergence), (2) larger vision-encoder ensembles (SigLIP / CLIP ViT-L/14) at higher resolution (`512px`+), and (3) code-signing Windows CI release binaries for Smart App Control compatibility.

## Blocked / External
- **Physical Voice-Assistant Testing:** Requires physical Siri, Google Assistant, Alexa, and Meta AI devices.
- **Voice-Cloning Resistance:** Requires a licensed local voice-cloning synthesis model + purification benchmark.
- **CA-Issued C2PA Signing:** Requires a production CA-issued signing certificate.
