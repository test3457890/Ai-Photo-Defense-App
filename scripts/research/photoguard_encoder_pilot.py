#!/usr/bin/env python3
"""PhotoGuard-style diffusion VAE encoder attack for private, local research.

Original implementation of the published encoder objective; no PhotoGuard code or
weights are copied. This produces an experimental candidate, not proven protection.
Use only with a licensed local safetensors diffusion model and authorized images.
"""
import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import time

os.environ["HF_HUB_OFFLINE"] = "1"
os.environ["HF_HUB_DISABLE_TELEMETRY"] = "1"

import numpy as np
from PIL import Image
import torch
from diffusers import AutoencoderKL
from skimage.metrics import peak_signal_noise_ratio, structural_similarity


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("image", type=Path)
    parser.add_argument("model_dir", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--epsilon", type=int, default=8)
    parser.add_argument("--steps", type=int, default=40)
    parser.add_argument("--objective", choices=("photoguard_target", "pca_minus"),
                        default="photoguard_target")
    parser.add_argument("--mask", type=Path,
                        help="White edit region; optimize only visible unmasked pixels for inpainting")
    args = parser.parse_args()
    if args.output.exists() or args.output.with_suffix(".json").exists():
        raise FileExistsError("Candidate or report exists")
    if not (1 <= args.epsilon <= 32 and 1 <= args.steps <= 1000):
        raise ValueError("Invalid research budget")
    torch.set_num_threads(4)
    device = "cuda" if torch.cuda.is_available() else "cpu"
    image = Image.open(args.image).convert("RGB")
    if image.size != (512, 512):
        raise ValueError("This pilot requires a 512x512 image")
    original_u8 = np.asarray(image).copy()
    original = torch.from_numpy(original_u8).to(device=device, dtype=torch.float32)
    original = original.permute(2, 0, 1).unsqueeze(0) / 255.0
    if args.mask:
        edit_mask_u8 = np.asarray(Image.open(args.mask).convert("L"))
        if edit_mask_u8.shape != (512, 512):
            raise ValueError("Mask must be 512x512")
        edit_mask = torch.from_numpy((edit_mask_u8 > 127).astype(np.float32)).to(device)[None, None]
        keep = 1 - edit_mask
    else:
        keep = torch.ones((1, 1, 512, 512), device=device)
    model = AutoencoderKL.from_pretrained(
        args.model_dir, subfolder="vae", variant="fp16", use_safetensors=True,
        local_files_only=True, torch_dtype=torch.float32
    ).to(device).eval()
    for parameter in model.parameters():
        parameter.requires_grad_(False)
    x = original * 2 - 1
    target_image = torch.zeros_like(x)  # neutral gray in [-1, 1]
    with torch.no_grad():
        target_latent = model.encode(target_image).latent_dist.mean.detach()

        def objective(tensor):
            posterior = model.encode(tensor * keep).latent_dist
            if args.objective == "pca_minus":
                return (posterior.mean.square() + posterior.std.square()).mean()
            return (posterior.mean - target_latent).square().mean()

        initial_distance = objective(x).item()
    epsilon = args.epsilon / 255.0 * 2
    step_size = min(1.0 / 255.0 * 2, epsilon)
    candidate = x.detach().clone()
    trace = []
    t0 = time.perf_counter()
    for _ in range(args.steps):
        candidate.requires_grad_(True)
        distance = objective(candidate)
        grad = torch.autograd.grad(distance, candidate)[0]
        with torch.no_grad():
            candidate = candidate - step_size * grad.sign() * keep
            candidate = torch.maximum(torch.minimum(candidate, x + epsilon), x - epsilon)
            candidate = (candidate * keep + x * (1 - keep)).clamp(-1, 1).detach()
        trace.append(float(distance.detach()))
    elapsed = time.perf_counter() - t0
    pixels = ((candidate[0].permute(1, 2, 0) + 1) * 127.5).round().clamp(0, 255)
    output_u8 = pixels.to("cpu", dtype=torch.uint8).numpy()
    max_delta = int(np.abs(output_u8.astype(np.int16) - original_u8.astype(np.int16)).max())
    if max_delta > args.epsilon or max_delta == 0:
        raise ValueError(f"Invalid pixel modification: {max_delta}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(output_u8).save(args.output)
    report = {
        "schema_version": 1,
        "method": ("PCA-minus VAE posterior objective (mask-aware adaptation)" if args.mask else "PCA-minus VAE posterior objective")
                  if args.objective == "pca_minus" else
                  ("PhotoGuard-style masked-image VAE encoder target attack (original reimplementation)" if args.mask else "VAE encoder target attack without inpainting mask"),
        "objective": args.objective,
        "source_method": ("https://github.com/Parth-Badgujar/diffusion-immunization" if args.objective == "pca_minus"
                          else "https://github.com/MadryLab/photoguard"),
        "source_commit": ("40ea2600f1bacb483a8d42be51052b4afbdf7833" if args.objective == "pca_minus"
                          else "686bea75c786cb46c88fc396a0cd0ee3d7d28c2e"),
        "method_difference": ("PCA-minus objective with mask-aware inpainting adapter and consistent [-1,1] pixel clamping; not the unmodified reference implementation"
                              if args.objective == "pca_minus" else "Original encoder-objective reimplementation"),
        "edit_mask_sha256": sha256(args.mask) if args.mask else None,
        "source_sha256": sha256(args.image),
        "candidate_sha256": sha256(args.output),
        "model_vae_sha256": sha256(args.model_dir / "vae" / "diffusion_pytorch_model.fp16.safetensors"),
        "epsilon_8bit": args.epsilon,
        "steps": args.steps,
        "step_size_8bit": 1,
        "max_actual_channel_delta": max_delta,
        "psnr_db": peak_signal_noise_ratio(original_u8, output_u8, data_range=255),
        "ssim": structural_similarity(original_u8, output_u8, channel_axis=2, data_range=255),
        "vae_target_distance_before": initial_distance,
        "vae_target_distance_after": trace[-1],
        "distance_trace": trace,
        "seconds_optimization": elapsed,
        "device": device,
        "gpu": torch.cuda.get_device_name(0) if device == "cuda" else None,
        "versions": {name: importlib.metadata.version(name) for name in ("torch", "diffusers", "numpy", "scikit-image")},
        "ai_efficacy": "not evaluated",
    }
    args.output.with_suffix(".json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k != "distance_trace"}, indent=2))


if __name__ == "__main__":
    main()
