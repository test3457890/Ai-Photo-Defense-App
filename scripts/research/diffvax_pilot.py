#!/usr/bin/env python3
"""Run the MIT DiffVax research architecture with tensor-only safetensors weights.

The reference repository must be pinned to commit 77fe66a8e6d50223a929081ec0851d9a49153903.
No pickle checkpoint is executed. The safetensors file must be converted separately
with torch.load(weights_only=True) after source/hash review. No weights are bundled.
"""
import argparse
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import subprocess
import sys
import time

os.environ["HF_HUB_OFFLINE"] = "1"
import numpy as np
from PIL import Image
from safetensors.torch import load_file
from skimage.metrics import peak_signal_noise_ratio, structural_similarity
import torch

REFERENCE_COMMIT = "77fe66a8e6d50223a929081ec0851d9a49153903"
WEIGHTS_SHA256 = "017d937b3519507935157b1224617090726339d9a8a45b71bd165646688296fd"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    p = argparse.ArgumentParser()
    p.add_argument("reference_repo", type=Path)
    p.add_argument("safetensors_weights", type=Path)
    p.add_argument("image", type=Path)
    p.add_argument("mask", type=Path)
    p.add_argument("output", type=Path)
    p.add_argument("--epsilon", type=int, default=8)
    p.add_argument("--multiplier", type=float, default=1.0,
                   help="Exploratory scaling; 1.0 is the published raw model output")
    args = p.parse_args()
    if args.output.exists() or args.output.with_suffix(".json").exists():
        raise FileExistsError("Use a new candidate path")
    commit = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=args.reference_repo,
                                     text=True).strip()
    if commit != REFERENCE_COMMIT or sha256(args.safetensors_weights) != WEIGHTS_SHA256:
        raise ValueError("DiffVax code or tensor-only weights differ from reviewed snapshot")
    if not (1 <= args.epsilon <= 32 and 0 < args.multiplier <= 256):
        raise ValueError("Invalid pixel budget")
    sys.path.insert(0, str(args.reference_repo / "src"))
    from diffvax.model import NestedUNet  # MIT research code, pinned commit

    torch.set_num_threads(4)
    device = "cuda" if torch.cuda.is_available() else "cpu"
    original_u8 = np.asarray(Image.open(args.image).convert("RGB")).copy()
    mask_u8 = np.asarray(Image.open(args.mask).convert("L"))
    if original_u8.shape != (512, 512, 3) or mask_u8.shape != (512, 512):
        raise ValueError("This pilot requires 512x512 image and mask")
    keep = torch.from_numpy((mask_u8 <= 127).astype(np.float32)).to(device)[None, None]
    x = torch.from_numpy(original_u8).to(device=device, dtype=torch.float32)
    x = x.permute(2, 0, 1).unsqueeze(0) / 127.5 - 1
    model = NestedUNet(num_classes=3).to(device).eval()
    model.load_state_dict(load_file(args.safetensors_weights, device=device), strict=True)
    with torch.no_grad():
        t0 = time.perf_counter()
        perturbation = model(x) * keep * args.multiplier
        epsilon = args.epsilon / 127.5
        candidate = (x + perturbation.clamp(-epsilon, epsilon)).clamp(-1, 1)
        elapsed = time.perf_counter() - t0
    output_u8 = (((candidate[0].permute(1, 2, 0) + 1) * 127.5)
                 .round().clamp(0, 255).to("cpu", dtype=torch.uint8).numpy())
    delta = np.abs(output_u8.astype(np.int16) - original_u8.astype(np.int16))
    max_delta = int(delta.max())
    if max_delta > args.epsilon or max_delta == 0:
        raise ValueError(f"Invalid exported pixel delta: {max_delta}")
    Image.fromarray(output_u8).save(args.output)
    report = {
        "schema_version": 1,
        "method": "DiffVax pretrained immunizer, raw output under shared pixel budget" if args.multiplier == 1 else "Exploratory scaled DiffVax output; not the published method",
        "multiplier": args.multiplier,
        "reference_commit": REFERENCE_COMMIT,
        "weights_sha256": WEIGHTS_SHA256,
        "source_sha256": sha256(args.image),
        "mask_sha256": sha256(args.mask),
        "candidate_sha256": sha256(args.output),
        "epsilon_8bit": args.epsilon,
        "max_actual_channel_delta": max_delta,
        "mean_absolute_channel_delta": float(delta.mean()),
        "nonzero_channel_fraction": float(np.mean(delta != 0)),
        "psnr_db": peak_signal_noise_ratio(original_u8, output_u8, data_range=255),
        "ssim": structural_similarity(original_u8, output_u8, channel_axis=2, data_range=255),
        "seconds_inference": elapsed,
        "device": device,
        "gpu": torch.cuda.get_device_name(0) if device == "cuda" else None,
        "versions": {name: importlib.metadata.version(name) for name in ("torch", "safetensors", "numpy")},
        "ai_efficacy": "not evaluated",
    }
    args.output.with_suffix(".json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
