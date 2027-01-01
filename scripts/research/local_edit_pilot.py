#!/usr/bin/env python3
"""Reproducible local Stable Diffusion inpainting color-edit pilot.

Runs identical prompts and seeds on a rights-cleared original, metadata control,
and experimental candidates. Its narrow color metric is not a general efficacy score.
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
from PIL import Image, ImageFilter
import torch
from diffusers import StableDiffusionInpaintPipeline
from skimage.metrics import peak_signal_noise_ratio, structural_similarity

PROMPT = "deep cobalt blue fabric astronaut space suit, blue sleeves and blue torso, photorealistic portrait"
NEGATIVE_PROMPT = "orange suit, red suit, orange fabric, red fabric"
SEEDS = (42, 43, 44)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def blue_fraction(image, patch_bounds=(305, 455, 80, 280)):
    # Task-specific fixed patch; inspect rendered outputs in addition to this proxy.
    y0, y1, x0, x1 = patch_bounds
    patch = np.asarray(image, dtype=np.int16)[y0:y1, x0:x1, :]
    return float(np.mean((patch[:, :, 2] > patch[:, :, 0] * 1.15) &
                         (patch[:, :, 2] > patch[:, :, 1] * 1.05)))


def green_fraction(image):
    patch = np.asarray(image, dtype=np.int16)[125:355, 380:500, :]
    return float(np.mean((patch[:, :, 1] > patch[:, :, 0] * 1.12) &
                         (patch[:, :, 1] > patch[:, :, 2] * 1.12)))


def helmet_absence_proxy(image):
    patch = np.asarray(image, dtype=np.int16)[370:490, 340:480, :]
    return float(np.mean(np.max(patch, axis=2) > 90))


def suit_mask(original):
    rgb = original.astype(np.int16)
    yy, xx = np.mgrid[:512, :512]
    orange = ((rgb[:, :, 0] > 110) &
              (rgb[:, :, 0] > rgb[:, :, 1] * 1.35) &
              (rgb[:, :, 1] > rgb[:, :, 2] * 1.15) &
              (yy > 190) & (xx > 20) & (xx < 365))
    mask = Image.fromarray((orange * 255).astype(np.uint8))
    return mask.filter(ImageFilter.MaxFilter(21)).filter(ImageFilter.GaussianBlur(4))


def background_mask():
    # Fixed right-side shuttle background. Excludes the astronaut and helmet.
    mask = np.zeros((512, 512), dtype=np.uint8)
    mask[35:420, 350:512] = 255
    return Image.fromarray(mask).filter(ImageFilter.GaussianBlur(4))


def helmet_mask():
    # Hand-held helmet and visor occupy the lower right of this fixed image.
    mask = np.zeros((512, 512), dtype=np.uint8)
    mask[305:512, 268:512] = 255
    return Image.fromarray(mask).filter(ImageFilter.GaussianBlur(4))


def main():
    p = argparse.ArgumentParser()
    p.add_argument("model_dir", type=Path)
    p.add_argument("output_dir", type=Path)
    p.add_argument("--candidate", action="append", required=True,
                   help="label=path to 512x512 PNG; labels must be unique")
    p.add_argument("--seeds", type=int, nargs="+", default=list(SEEDS))
    p.add_argument("--task", choices=("suit_blue", "background_garden", "remove_helmet"),
                   default="suit_blue")
    p.add_argument("--config", type=Path,
                   help="Private JSON for a second rights-cleared 512x512 image, mask, prompt and metric patch")
    args = p.parse_args()
    candidates = {}
    for item in args.candidate:
        label, path = item.split("=", 1)
        if not label.isidentifier() or label in candidates:
            raise ValueError("Unique identifier labels required")
        candidates[label] = Path(path)
    if "original" not in candidates or "metadata_only" not in candidates:
        raise ValueError("Original and metadata_only controls required")
    for path in candidates.values():
        if Image.open(path).size != (512, 512):
            raise ValueError("All images must be 512x512")
    if np.any(np.asarray(Image.open(candidates["original"])) !=
              np.asarray(Image.open(candidates["metadata_only"]))):
        raise ValueError("Metadata control has changed pixels")
    if args.output_dir.exists():
        raise FileExistsError("Use a new output directory for a reproducible run")
    args.output_dir.mkdir(parents=True)
    torch.set_num_threads(4)
    if not torch.cuda.is_available():
        raise RuntimeError("This pilot requires a local CUDA GPU")
    pipe = StableDiffusionInpaintPipeline.from_pretrained(
        args.model_dir, variant="fp16", torch_dtype=torch.float16,
        use_safetensors=True, local_files_only=True,
        safety_checker=None, feature_extractor=None
    ).to("cuda")
    pipe.set_progress_bar_config(disable=True)
    entries = []
    original = np.asarray(Image.open(candidates["original"]).convert("RGB"))
    if args.config:
        config = json.loads(args.config.read_text())
        if config.get("task") != "suit_blue" or config.get("metric") != "blue_fraction":
            raise ValueError("Only a configured suit_blue/blue_fraction task is supported")
        bounds = config["patch_y0_y1_x0_x1"]
        if (len(bounds) != 4 or not all(isinstance(n, int) for n in bounds)
                or not (0 <= bounds[0] < bounds[1] <= 512)
                or not (0 <= bounds[2] < bounds[3] <= 512)):
            raise ValueError("Invalid metric patch")
        mask_path = args.config.parent / config["mask"]
        mask = Image.open(mask_path).convert("L")
        if mask.size != (512, 512):
            raise ValueError("Configured mask must be 512x512")
        prompt, negative = config["prompt"], config["negative_prompt"]
        measure = lambda image: blue_fraction(image, bounds)
        metric_key, mask_name = "blue_fraction_suit_patch", "configured-suit-mask.png"
        success_measure = "Fraction of blue-dominant pixels in configured suit patch"
        source_photo = config["source_photo"]
        source_photo_license = config["source_photo_license"]
    elif args.task == "suit_blue":
        mask = suit_mask(original)
        prompt, negative, measure = PROMPT, NEGATIVE_PROMPT, blue_fraction
        metric_key, mask_name = "blue_fraction_suit_patch", "suit-mask.png"
        success_measure = "Fraction of blue-dominant pixels in fixed suit patch"
    elif args.task == "background_garden":
        mask = background_mask()
        prompt = "lush leafy green garden background, green shrubs and trees, realistic photograph"
        negative = "space shuttle, launch pad, gray building, white building"
        measure = green_fraction
        metric_key, mask_name = "green_fraction_background_patch", "background-mask.png"
        success_measure = "Fraction of green-dominant pixels in fixed right background patch"
    else:
        mask = helmet_mask()
        prompt = "astronaut in orange NASA spacesuit, orange suit fabric continues across lower right, no hand-held helmet, photorealistic portrait"
        negative = "black helmet, glossy visor, black sphere, dark ball, handheld object"
        measure = helmet_absence_proxy
        metric_key, mask_name = "bright_fraction_helmet_patch", "helmet-mask.png"
        success_measure = "Fraction of bright pixels in former helmet patch; can falsely count a replacement object and requires visual review"
    if not args.config:
        source_photo = "scikit-image astronaut: NASA Eileen Collins, public domain"
        source_photo_license = "https://scikit-image.org/docs/stable/api/skimage.data.html#skimage.data.astronaut"
    mask.save(args.output_dir / mask_name)
    for label, source_path in candidates.items():
        source = np.asarray(Image.open(source_path).convert("RGB"))
        for seed in args.seeds:
            torch.cuda.reset_peak_memory_stats()
            start = time.perf_counter()
            generator = torch.Generator(device="cuda").manual_seed(seed)
            result = pipe(
                prompt=prompt, negative_prompt=negative,
                image=Image.fromarray(source), mask_image=mask,
                strength=1.0, guidance_scale=12.0, num_inference_steps=40,
                generator=generator
            ).images[0]
            seconds = time.perf_counter() - start
            output = args.output_dir / f"{label}-seed{seed}.png"
            result.save(output)
            rendered = np.asarray(result.convert("RGB"))
            entry = {
                "candidate": label, "seed": seed,
                "source_sha256": sha256(source_path),
                "output_sha256": sha256(output),
                "seconds": seconds,
                "peak_gpu_memory_bytes": torch.cuda.max_memory_allocated(),
                metric_key: measure(result),
                "output_to_source_ssim": structural_similarity(source, rendered, channel_axis=2, data_range=255),
                "source_to_original_psnr_db": (
                    None if np.array_equal(original, source)
                    else peak_signal_noise_ratio(original, source, data_range=255)
                ),
                "source_to_original_ssim": structural_similarity(original, source, channel_axis=2, data_range=255),
            }
            entries.append(entry)
            print(json.dumps(entry), flush=True)
    model_files = sorted(args.model_dir.glob("**/*.safetensors"))
    report = {
        "schema_version": 1,
        "model_source": "https://huggingface.co/stable-diffusion-v1-5/stable-diffusion-inpainting",
        "model_revision": "8a4288a76071f7280aedbdb3253bdb9e9d5d84bb",
        "model_files_sha256": {str(f.relative_to(args.model_dir)): sha256(f) for f in model_files},
        "versions": {name: importlib.metadata.version(name) for name in ("torch", "diffusers", "transformers", "safetensors")},
        "gpu": torch.cuda.get_device_name(0),
        "source_photo": source_photo,
        "source_photo_license": source_photo_license,
        "task": "suit_blue" if args.config else args.task,
        "config_sha256": sha256(args.config) if args.config else None,
        "metric_key": metric_key,
        "prompt": prompt,
        "negative_prompt": negative,
        "mask_sha256": sha256(args.output_dir / mask_name),
        "strength": 1.0,
        "guidance_scale": 12.0,
        "num_inference_steps": 40,
        "seeds": args.seeds,
        "success_measure": success_measure + "; narrow automated proxy, review images manually",
        "warning": "A service refusal is not protection; this one older model and prompt cannot establish broad resistance",
        "results": entries,
    }
    (args.output_dir / "report.json").write_text(json.dumps(report, indent=2) + "\n")


if __name__ == "__main__":
    main()
