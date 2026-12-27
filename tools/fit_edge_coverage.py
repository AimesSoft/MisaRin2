#!/usr/bin/env python3
"""Offline calibration for edge softening level 1. Run from the repository root.

    python3 -m pip install numpy torch
    python3 tools/fit_edge_coverage.py

Only the generated Rust constants ship. The Rust example renders its own
paired strokes, so neither user images nor network access are required for
the fit. Tested on Apple Silicon with PyTorch 2.16.0 and NumPy 2.5.5. Seeds
are fixed, but different BLAS/compiler versions can give different fits.
Compare the end-to-end brush tests before replacing the checked-in tables.
"""

import argparse
import subprocess
from pathlib import Path

import numpy as np
import torch
from torch import nn

DESTINATION = Path("crates/misa-rin-engine/src/cpu_filters/edge_coverage/coefficients.rs")
PROFILES = ("cel", "scan", "transparent", "binary")


class Ramp(nn.Module):
    """The same C1-continuous positive ramp as edge_coverage::ramp."""

    def forward(self, x):
        return torch.where(x.abs() > 0.25, x.relu(), (x + 0.25).square())


def optimize(model, objective, count, batch_size, steps, rate):
    optimizer = torch.optim.AdamW(model.parameters(), lr=rate)
    schedule = torch.optim.lr_scheduler.OneCycleLR(
        optimizer, max_lr=rate, total_steps=steps, pct_start=0.08
    )
    for _ in range(steps):
        loss = objective(torch.randint(count, (batch_size,)))
        optimizer.zero_grad(set_to_none=True)
        loss.backward()
        optimizer.step()
        schedule.step()


def fit_coverage(path):
    torch.set_num_threads(4)
    torch.manual_seed(89)
    # 64 local geometry features, source profile, target alpha, input bit, pad.
    row = np.dtype([("features", "<f4", 64), ("labels", "u1", 4)])
    samples = np.memmap(path, dtype=row, mode="r")
    x = torch.from_numpy(samples["features"].copy())
    kind, reference, inside, _ = samples["labels"].copy().T
    # Regress the fraction of the other colour, symmetrically for both
    # polarities. Geometric fills and 50% thresholds share the centred head.
    target = np.where(inside, 255 - reference, reference).astype("f") / 255.0
    y = torch.from_numpy(target)
    head = torch.from_numpy(np.where(kind >= 3, 0, 1 + inside + 2 * kind).astype("i8"))
    weights = torch.from_numpy(np.array([1.3, 1.3, 3.0, 0.7, 1.0], dtype="f")[kind])
    model = nn.Sequential(
        nn.Linear(64, 32), Ramp(), nn.Linear(32, 16), Ramp(), nn.Linear(16, 7)
    )

    def error(index):
        prediction = model(x[index]).gather(1, head[index, None]).squeeze(1)
        return prediction - y[index]

    def objective(index):
        squared = error(index).square()
        return ((torch.sqrt(squared + 0.0005) + 2 * squared) * weights[index]).mean()

    split = len(x) - 300_000
    optimize(model, objective, split, 4096, 40_000, 0.006)
    with torch.no_grad():
        mae = error(slice(split, None)).abs().numpy() * 255
        for k, label in enumerate((*PROFILES, "area")):
            print(f"{label} local coverage MAE {mae[kind[split:] == k].mean():.3f}")
    return model


def fit_source(paths):
    torch.set_num_threads(3)
    torch.manual_seed(77)

    def histograms(path):
        # Every path has four binary rasters, one for each source.
        # 316 contour features followed by 376 local mask features.
        panels = 24_576 if path.stem == "pressure" else 8_192
        data = np.fromfile(path, dtype="<u4").reshape(panels * 4, 692)
        v = torch.from_numpy(data.astype("f"))
        return torch.sqrt(v / v.sum(1, keepdim=True).clamp(1.0)) * 15.0

    samples = [histograms(path) for path in paths]
    x = torch.cat([v[:-1024] for v in samples])
    y = torch.arange(len(x)) % 4
    model = nn.Sequential(
        nn.Linear(692, 24), Ramp(), nn.Linear(24, 12), Ramp(), nn.Linear(12, 4)
    )

    def objective(index):
        # Keep the four versions of each drawing together. Subtracting
        # their mean logits in the auxiliary loss removes the common
        # composition and rewards the difference between the four edges.
        group = index[: len(index) // 4] // 4
        index = (4 * group[:, None] + torch.arange(4)).flatten()
        scores = model(x[index])
        grouped = scores.view(-1, 4, 4)
        relative = grouped - grouped.mean(1, keepdim=True)

        def loss(logits):
            return nn.functional.cross_entropy(logits, y[index], label_smoothing=0.012)

        return 0.75 * loss(scores) + 0.25 * loss(relative.reshape(-1, 4))

    optimize(model, objective, len(x), 384, 26_000, 0.015)
    with torch.no_grad():
        for path, v in zip(paths, samples, strict=True):
            correct = model(v[-1024:]).argmax(1) == y[:1024]
            for label, rate in zip(PROFILES, correct.float().view(-1, 4).mean(0)):
                print(f"{path.stem} {label} classification on held-out panels {rate:.1%}")
    return model


def matrix(name, layer):
    values = np.vstack((layer.weight.detach().numpy().T, layer.bias.detach().numpy()))
    scale = 2 ** int(np.floor(np.log2(32766 / np.abs(values).max())))
    quantized = np.rint(values * scale).astype(np.int16)
    n, m = quantized.shape
    rows = "".join("    [" + ", ".join(map(str, row)) + "],\n" for row in quantized)
    return (
        "#[rustfmt::skip]\n"
        f"pub(super) static {name}: [[f32; {m}]; {n}] = unpack({scale}., [\n"
        f"{rows}]);\n\n"
    )


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--samples", type=Path, default=Path("target/edge-samples"))
    cli.add_argument("--reuse", action="store_true", help="use existing .dat files")
    cli.add_argument("--output", type=Path, default=DESTINATION)
    args = cli.parse_args()
    args.samples.mkdir(parents=True, exist_ok=True)
    coverage = args.samples / "coverage.dat"
    sources = [
        args.samples / f"{kind}.dat" for kind in ("tiny", "shoulders", "profiles", "pressure")
    ]
    if not args.reuse:
        for path in (coverage, *sources):
            with path.open("wb") as stream:
                subprocess.run(
                    [
                        "cargo", "run", "-p", "misa-rin-engine", "--example",
                        "edge_samples", "--", path.stem,
                    ],
                    stdout=stream,
                    check=True,
                )

    output = """// Generated by tools/fit_edge_coverage.py with the built-in cel and pencil tips.
// Input-major fixed-point tables. Last row of each matrix is the bias.
use super::unpack;

"""
    for model, names in [
        (fit_coverage(coverage), ("SHAPE", "PROFILE", "COVERAGE")),
        (fit_source(sources), ("CONTOUR", "CLASSIFY", "SOURCE")),
    ]:
        for name, layer in zip(names, model[::2], strict=True):
            output += matrix(name, layer)
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(output.rstrip() + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
