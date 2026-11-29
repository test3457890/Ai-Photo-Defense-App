#!/usr/bin/env python3
"""Measure whether CLIP perturbations survive common image transformations.

Uses the publisher's native OpenCLIP model and reports encoder similarity only.
This is not a measure of downstream generative-edit resistance.
"""
import argparse
import hashlib
import io
import json
import os
from pathlib import Path
import time

os.environ["HF_HUB_OFFLINE"] = "1"
import numpy as np
import open_clip
from PIL import Image, ImageFilter
import torch
from torch.nn import functional as F

EXPECTED_SHA256 = "ac4f8c4b88af6d963118cbf40ad93176d092abbedfcb752601ae1866352656e6"


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def transform(image, name):
    if name == "identity":
        return image
    if name == "jpeg85":
        stream = io.BytesIO()
        image.save(stream, format="JPEG", quality=85, subsampling=2)
        return Image.open(io.BytesIO(stream.getvalue())).convert("RGB")
    if name == "median3":
        return image.filter(ImageFilter.MedianFilter(3))
    if name == "resize50":
        return image.resize((256, 256), Image.Resampling.LANCZOS).resize((512, 512), Image.Resampling.LANCZOS)
    raise ValueError(name)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("native_model", type=Path)
    parser.add_argument("original", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    if args.report.exists():
        raise FileExistsError(args.report)
    if sha256(args.native_model) != EXPECTED_SHA256:
        raise ValueError("Native OpenCLIP checkpoint hash mismatch")
    device = "cuda" if torch.cuda.is_available() else "cpu"
    model, _, preprocess = open_clip.create_model_and_transforms(
        "ViT-B-32-quickgelu", pretrained=str(args.native_model)
    )
    model = model.to(device).eval()
    for parameter in model.parameters():
        parameter.requires_grad_(False)
    original = Image.open(args.original).convert("RGB")
    candidate = Image.open(args.candidate).convert("RGB")
    rows = []
    for name in ("identity", "jpeg85", "median3", "resize50"):
        a = transform(original, name)
        b = transform(candidate, name)
        pixels_a = np.asarray(a, dtype=np.int16)
        pixels_b = np.asarray(b, dtype=np.int16)
        with torch.no_grad():
            t0 = time.perf_counter()
            x_a = preprocess(a).unsqueeze(0).to(device)
            x_b = preprocess(b).unsqueeze(0).to(device)
            emb_a = model.encode_image(x_a, normalize=True)
            emb_b = model.encode_image(x_b, normalize=True)
            if device == "cuda":
                torch.cuda.synchronize()
            seconds = time.perf_counter() - t0
            cosine = F.cosine_similarity(emb_a, emb_b).item()
        delta = pixels_b - pixels_a
        rows.append({
            "transform": name,
            "cosine_original_vs_candidate": cosine,
            "mean_absolute_pixel_delta": float(np.abs(delta).mean()),
            "max_absolute_pixel_delta": int(np.abs(delta).max()),
            "nonzero_channel_fraction": float(np.mean(delta != 0)),
            "seconds_two_encodes": seconds,
        })
    report = {
        "schema_version": 1,
        "model_sha256": EXPECTED_SHA256,
        "original_sha256": sha256(args.original),
        "candidate_sha256": sha256(args.candidate),
        "device": device,
        "preprocessing": "canonical OpenCLIP validation resize/crop; image is square",
        "results": rows,
        "warning": "CLIP cosine and residual survival do not establish generative editing resistance",
    }
    args.report.write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
