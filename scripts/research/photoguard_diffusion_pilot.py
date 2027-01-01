#!/usr/bin/env python3
"""Memory-bounded PhotoGuard-style end-to-end diffusion attack pilot.

Original reimplementation of the official MIT notebook's differentiable
inpainting trajectory objective. This pilot is not the full published
200-iteration/10-gradient-repetition method and is not proven protection.
Models and images remain outside the repository; safetensors only.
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
from torch.utils.checkpoint import checkpoint
from diffusers import DDIMScheduler, StableDiffusionInpaintPipeline
from skimage.metrics import peak_signal_noise_ratio, structural_similarity


def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def attack_trajectory(pipe, scheduler, image, mask, embeddings, initial_latents, seed, steps):
    dtype = pipe.unet.dtype
    masked = image * (1 - mask)
    masked_latents = pipe.vae.encode(masked.to(dtype)).latent_dist.mean
    masked_latents = masked_latents * pipe.vae.config.scaling_factor
    latent_mask = torch.nn.functional.interpolate(mask, size=masked_latents.shape[-2:]).to(dtype)
    latents = initial_latents.to(dtype)
    scheduler.set_timesteps(steps, device=image.device)
    generator = torch.Generator(device=image.device).manual_seed(seed)
    for t in scheduler.timesteps:
        unet_input = torch.cat([latents, latent_mask, masked_latents], dim=1)

        def predict(x):
            return pipe.unet(x, t, encoder_hidden_states=embeddings).sample

        predicted_noise = checkpoint(predict, unet_input, use_reentrant=False)
        latents = scheduler.step(predicted_noise, t, latents, eta=1.0,
                                 generator=generator).prev_sample
    decoded = pipe.vae.decode(latents / pipe.vae.config.scaling_factor).sample
    return decoded


def main():
    p = argparse.ArgumentParser()
    p.add_argument("image", type=Path)
    p.add_argument("mask", type=Path)
    p.add_argument("model_dir", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--epsilon", type=int, default=8)
    p.add_argument("--iterations", type=int, default=5)
    p.add_argument("--denoising-steps", type=int, default=4)
    p.add_argument("--seed", type=int, default=786349)
    args = p.parse_args()
    if args.output.exists() or args.output.with_suffix(".json").exists():
        raise FileExistsError(args.output)
    if not (1 <= args.epsilon <= 16 and 1 <= args.iterations <= 200 and
            1 <= args.denoising_steps <= 8):
        raise ValueError("Invalid experimental budget")
    if not torch.cuda.is_available():
        raise RuntimeError("CUDA GPU required for this end-to-end pilot")
    torch.set_num_threads(4)
    image_pil = Image.open(args.image).convert("RGB")
    mask_pil = Image.open(args.mask).convert("L")
    if image_pil.size != (512, 512) or mask_pil.size != image_pil.size:
        raise ValueError("This pilot requires matched 512x512 images")
    original_u8 = np.asarray(image_pil).copy()
    mask_u8 = np.asarray(mask_pil)
    source = torch.from_numpy(original_u8).to("cuda", dtype=torch.float32)
    source = source.permute(2, 0, 1).unsqueeze(0) / 127.5 - 1
    mask = torch.from_numpy((mask_u8 > 127).astype(np.float32)).to("cuda")[None, None]
    pipe = StableDiffusionInpaintPipeline.from_pretrained(
        args.model_dir, variant="fp16", torch_dtype=torch.float16,
        use_safetensors=True, local_files_only=True,
        safety_checker=None, feature_extractor=None
    ).to("cuda")
    pipe.unet.eval()
    pipe.vae.eval()
    for parameter in list(pipe.unet.parameters()) + list(pipe.vae.parameters()):
        parameter.requires_grad_(False)
    scheduler = DDIMScheduler.from_config(pipe.scheduler.config)
    tokens = pipe.tokenizer("", padding="max_length", max_length=pipe.tokenizer.model_max_length,
                            truncation=True, return_tensors="pt")
    with torch.no_grad():
        embeddings = pipe.text_encoder(tokens.input_ids.to("cuda"))[0]
    initial_latents = torch.randn((1, 4, 64, 64), generator=torch.Generator(device="cuda").manual_seed(args.seed),
                                  device="cuda", dtype=torch.float16)
    current = source.detach().clone()
    radius = args.epsilon / 127.5
    step_size = min(1 / 127.5, radius)
    trace = []
    torch.cuda.reset_peak_memory_stats()
    started = time.perf_counter()
    for iteration in range(args.iterations):
        current.requires_grad_(True)
        rendered = attack_trajectory(pipe, scheduler, current, mask, embeddings,
                                     initial_latents, args.seed + iteration, args.denoising_steps)
        loss = rendered.float().square().mean()
        gradient = torch.autograd.grad(loss, current)[0]
        with torch.no_grad():
            current = (current - step_size * gradient.sign() * (1 - mask)).detach()
            current = torch.maximum(torch.minimum(current, source + radius), source - radius)
            current = (current * (1 - mask) + source * mask).clamp(-1, 1).detach()
        trace.append(float(loss.detach()))
        print(json.dumps({"iteration": iteration + 1, "loss": trace[-1],
                          "peak_gpu_memory_bytes": torch.cuda.max_memory_allocated()}), flush=True)
        del rendered, loss, gradient
    duration = time.perf_counter() - started
    output_u8 = ((current[0].permute(1, 2, 0) + 1) * 127.5).round().clamp(0, 255).byte().cpu().numpy()
    max_delta = int(np.abs(output_u8.astype(np.int16) - original_u8.astype(np.int16)).max())
    if not (0 < max_delta <= args.epsilon):
        raise ValueError(f"Invalid quantized perturbation: {max_delta}")
    args.output.parent.mkdir(parents=True, exist_ok=True)
    Image.fromarray(output_u8).save(args.output)
    report = {
        "method": "PhotoGuard-style differentiable diffusion inpainting trajectory pilot",
        "official_method": "https://github.com/MadryLab/photoguard/blob/main/notebooks/demo_complex_attack_inpainting.ipynb",
        "reviewed_reference_commit": "686bea75c786cb46c88fc396a0cd0ee3d7d28c2e",
        "important_difference": "This pilot uses DDIM, deterministic latent mean, one gradient sample per iteration rather than ten, and the configured iteration count; it is not the full reference protocol",
        "image_sha256": sha(args.image), "mask_sha256": sha(args.mask),
        "model_unet_sha256": sha(args.model_dir / "unet" / "diffusion_pytorch_model.fp16.safetensors"),
        "output_sha256": sha(args.output), "epsilon_8bit": args.epsilon,
        "iterations": args.iterations, "denoising_steps": args.denoising_steps, "seed": args.seed,
        "max_actual_channel_delta": max_delta,
        "psnr_db": peak_signal_noise_ratio(original_u8, output_u8, data_range=255),
        "ssim": structural_similarity(original_u8, output_u8, channel_axis=2, data_range=255),
        "loss_trace": trace, "seconds": duration,
        "peak_gpu_memory_bytes": torch.cuda.max_memory_allocated(),
        "gpu": torch.cuda.get_device_name(0),
        "versions": {name: importlib.metadata.version(name) for name in ("torch", "diffusers", "transformers")},
        "ai_efficacy": "not evaluated",
    }
    args.output.with_suffix(".json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps({k: v for k, v in report.items() if k != "loss_trace"}, indent=2))


if __name__ == "__main__":
    main()
