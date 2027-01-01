#!/usr/bin/env python3
"""Convert the reviewed DiffVax tensor-only PyTorch archive to safetensors.

The archive is never loaded with unrestricted pickle. No model code is executed.
Keep both source and output weights outside the Git repository.
"""
import hashlib
import pickletools
from pathlib import Path
import sys
import zipfile

from safetensors.torch import save_file
import torch

EXPECTED_SHA256 = "b52500bf07a23aaf3d499adfaebe3e894c5d4fe2b4607fd6aa7fa64665bc43c0"
ALLOWED_GLOBALS = {
    "collections OrderedDict",
    "torch FloatStorage",
    "torch LongStorage",
    "torch._utils _rebuild_tensor_v2",
}


def main():
    source, output = map(Path, sys.argv[1:3])
    if output.exists():
        raise FileExistsError(output)
    with source.open("rb") as stream:
        actual = hashlib.file_digest(stream, "sha256").hexdigest()
    if actual != EXPECTED_SHA256:
        raise ValueError("DiffVax archive differs from reviewed snapshot")
    with zipfile.ZipFile(source) as archive:
        name = next(n for n in archive.namelist() if n.endswith("data.pkl"))
        payload = archive.read(name)
    globals_found = {str(arg) for op, arg, _ in pickletools.genops(payload)
                     if op.name == "GLOBAL"}
    if globals_found != ALLOWED_GLOBALS:
        raise ValueError(f"Unexpected pickle globals: {globals_found}")
    state = torch.load(source, map_location="cpu", weights_only=True)
    if not isinstance(state, dict) or len(state) != 212 or not all(
        isinstance(key, str) and isinstance(value, torch.Tensor)
        for key, value in state.items()
    ):
        raise ValueError("Unexpected tensor state")
    save_file({key: value.contiguous() for key, value in state.items()}, output)
    with output.open("rb") as stream:
        print(hashlib.file_digest(stream, "sha256").hexdigest())


if __name__ == "__main__":
    main()
