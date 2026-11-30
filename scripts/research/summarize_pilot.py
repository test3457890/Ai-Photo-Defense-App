#!/usr/bin/env python3
"""Summarize independent local-edit trial reports without claiming general efficacy."""
import argparse
from collections import defaultdict
import json
import math
from pathlib import Path
from statistics import mean


def main():
    p = argparse.ArgumentParser()
    p.add_argument("output", type=Path)
    p.add_argument("reports", type=Path, nargs="+")
    args = p.parse_args()
    if args.output.exists():
        raise FileExistsError(args.output)
    by_candidate = defaultdict(dict)
    models = []
    metric_keys = set()
    tasks = set()
    for path in args.reports:
        report = json.loads(path.read_text())
        metric_keys.add(report.get("metric_key", "blue_fraction_suit_patch"))
        tasks.add(report.get("task", "suit_blue"))
        models.append({"file": str(path), "model_revision": report["model_revision"],
                       "prompt": report["prompt"], "mask_sha256": report["mask_sha256"]})
        for row in report["results"]:
            key = row["candidate"]
            seed = row["seed"]
            if seed in by_candidate[key] and by_candidate[key][seed]["output_sha256"] != row["output_sha256"]:
                raise ValueError(f"Nonreproducible duplicate trial: {key}/{seed}")
            by_candidate[key][seed] = row
    if len(metric_keys) != 1 or len(tasks) != 1:
        raise ValueError("Reports must measure the same edit task and metric")
    metric_key = metric_keys.pop()
    task = tasks.pop()
    controls = by_candidate["original"]
    if not controls or not by_candidate["metadata_only"]:
        raise ValueError("Both controls required")
    seeds = sorted(controls)
    for seed in seeds:
        if (by_candidate["metadata_only"][seed]["output_sha256"] !=
                controls[seed]["output_sha256"]):
            raise ValueError("Metadata-only output differs from original")
    results = []
    for label, keyed in sorted(by_candidate.items()):
        rows = [keyed[seed] for seed in seeds if seed in keyed]
        if len(rows) != len(seeds):
            raise ValueError(f"Missing paired seeds for {label}")
        target_fraction = [r[metric_key] for r in rows]
        psnr = rows[0]["source_to_original_psnr_db"]
        if psnr is not None and not math.isfinite(psnr):
            psnr = None
        results.append({
            "candidate": label,
            "seeds": seeds,
            "target_fraction_by_seed": target_fraction,
            "mean_target_fraction": mean(target_fraction),
            "edit_success_count_threshold_0_5": sum(x >= 0.5 for x in target_fraction),
            "paired_mean_target_fraction_change_vs_original": mean(
                target_fraction[i] - controls[seed][metric_key]
                for i, seed in enumerate(seeds)
            ),
            "source_to_original_psnr_db": psnr,
            "source_to_original_ssim": rows[0]["source_to_original_ssim"],
            "mean_editor_seconds": mean(r["seconds"] for r in rows),
            "source_sha256": rows[0]["source_sha256"],
            "output_sha256_by_seed": [r["output_sha256"] for r in rows],
        })
    out = {
        "schema_version": 1,
        "scope": "One 512x512 public-domain photograph, one SD1.5 inpainting model, one edit prompt",
        "task": task,
        "metric_key": metric_key,
        "edit_success_rule": "At least half the pixels in the task-specific fixed patch have target color; visual review required",
        "models_and_prompts": models,
        "results": results,
        "conclusion_rule": "Do not claim protection from encoder changes, pixel changes, or an unreplicated small-seed score difference",
    }
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(out, indent=2, allow_nan=False) + "\n")
    print(json.dumps([{k: v for k, v in r.items() if k not in ("output_sha256_by_seed", "source_sha256")}
                      for r in results], indent=2, allow_nan=False))


if __name__ == "__main__":
    main()
