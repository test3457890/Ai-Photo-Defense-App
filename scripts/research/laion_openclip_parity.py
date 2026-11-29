#!/usr/bin/env python3
"""Compare the Rust LAION visual encoder to the publisher's native OpenCLIP checkpoint.

Requires optional torch, open_clip_torch and safetensors in an isolated environment.
Runs offline on a deterministic synthetic input. Does not establish AI edit resistance.
"""
import hashlib
import importlib.metadata
import json
import os
from pathlib import Path
import sys

os.environ["HF_HUB_OFFLINE"] = "1"
os.environ["HF_HUB_DISABLE_TELEMETRY"] = "1"

import open_clip
import torch
from torch.nn import functional as F

NATIVE_SHA256 = "ac4f8c4b88af6d963118cbf40ad93176d092abbedfcb752601ae1866352656e6"
HF_SHA256 = "74813fbcdc750f235c9784c367ca1394d2a5c25eb0aac92761752ac239db7cff"


def digest(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def main():
    native_path, rust_path, output_path = map(Path, sys.argv[1:4])
    if digest(native_path) != NATIVE_SHA256:
        raise ValueError("Native OpenCLIP model hash mismatch")
    rust = json.loads(rust_path.read_text())
    if rust["checkpoint_sha256"] != HF_SHA256:
        raise ValueError("Rust used a different LAION model")
    torch.set_num_threads(4)
    model = open_clip.create_model("ViT-B-32-quickgelu", pretrained=str(native_path)).eval()
    for parameter in model.parameters():
        parameter.requires_grad_(False)
    original = torch.tensor(
        [0.2 + (i % 255) / 500 for i in range(32 * 32 * 3)], dtype=torch.float32
    ).requires_grad_(True)
    pixels = original.view(32, 32, 3).permute(2, 0, 1).unsqueeze(0)
    pixels = F.interpolate(pixels, size=(224, 224), mode="bilinear", align_corners=False)
    mean = torch.tensor([0.48145466, 0.4578275, 0.40821073]).view(1, 3, 1, 1)
    std = torch.tensor([0.26862954, 0.2613026, 0.2757771]).view(1, 3, 1, 1)
    embedding = model.encode_image((pixels - mean) / std, normalize=False).flatten()
    energy = embedding.square().mean()
    (-energy).backward()
    norm_embedding = F.normalize(embedding, dim=0)
    rust_embedding = torch.tensor(rust["embedding"])
    rust_gradient = torch.tensor(rust["gradient"])
    embedding_error = (norm_embedding - rust_embedding).abs().max().item()
    gradient_error = (original.grad - rust_gradient).abs().max().item()
    energy_error = abs(energy.item() - rust["feature_energy"])
    report = {
        "schema_version": 1,
        "reference": "LAION native OpenCLIP safetensors, ViT-B-32-quickgelu, CPU f32",
        "reference_checkpoint_sha256": NATIVE_SHA256,
        "rust_checkpoint_sha256": HF_SHA256,
        "versions": {name: importlib.metadata.version(name) for name in ("torch", "open_clip_torch", "safetensors")},
        "preprocessing": "bilinear stretch to 224x224, CLIP normalization to match Rust; canonical OpenCLIP resize/crop differs",
        "feature_energy_openclip": energy.item(),
        "feature_energy_rust": rust["feature_energy"],
        "max_absolute_normalized_embedding_difference": embedding_error,
        "max_absolute_input_gradient_difference": gradient_error,
        "passed": energy_error < 1e-4 and embedding_error < 1e-4 and gradient_error < 1e-4,
        "scope": "One synthetic 32x32 input, visual encoder and input gradient only",
        "ai_efficacy": "not evaluated",
    }
    with output_path.open("x") as stream:
        json.dump(report, stream, indent=2)
        stream.write("\n")
    print(json.dumps(report, indent=2))
    if not report["passed"]:
        raise SystemExit("OpenCLIP parity failed")


if __name__ == "__main__":
    main()
