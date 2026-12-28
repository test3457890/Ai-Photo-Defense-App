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

## Blocked / External
- **Physical Voice-Assistant Testing:** Requires physical Siri, Google Assistant, Alexa, and Meta AI devices.
- **Voice-Cloning Resistance:** Requires a licensed local voice-cloning synthesis model + purification benchmark.
- **CA-Issued C2PA Signing:** Requires a production CA-issued signing certificate.
