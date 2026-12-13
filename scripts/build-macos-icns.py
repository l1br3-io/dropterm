#!/usr/bin/env python3
"""Build res/icons/DropTerm.icns from the DropTerm app SVG.

Maintainer one-shot generator, sibling of scripts/rasterize-tray-icon.sh:
rasterizes the scalable SVG via ImageMagick `convert` at each standard macOS
icon pixel size and packs the resulting PNGs into an Apple ICNS container.
CI and `just check` never call this script because ImageMagick is not a build
dependency.
"""

import argparse
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_SVG = (
    REPO_ROOT
    / "res"
    / "icons"
    / "hicolor"
    / "scalable"
    / "apps"
    / "io.github.l1br3_io.dropterm.svg"
)
DEFAULT_OUT = REPO_ROOT / "res" / "icons" / "DropTerm.icns"

PNG_MAGIC = b"\x89PNG\r\n\x1a\n"

# Standard macOS PNG-based ICNS OSTypes covering 1x and 2x Retina slots.
ICNS_SLOTS = (
    (b"icp4", 16),
    (b"icp5", 32),
    (b"icp6", 64),
    (b"ic07", 128),
    (b"ic08", 256),
    (b"ic09", 512),
    (b"ic10", 1024),
    (b"ic11", 32),
    (b"ic12", 64),
    (b"ic13", 256),
    (b"ic14", 512),
)


def rasterize_png(svg: Path, size: int, out_png: Path) -> bytes:
    # 1152 DPI renders the 64x64 viewBox at 1024x1024 before downscaling so
    # every icon slot stays crisp.
    subprocess.run(
        [
            "convert",
            "-background",
            "none",
            "-density",
            "1152",
            str(svg),
            "-resize",
            f"{size}x{size}",
            "-depth",
            "8",
            "-strip",
            f"PNG32:{out_png}",
        ],
        check=True,
    )
    data = out_png.read_bytes()
    if not data.startswith(PNG_MAGIC) or data[12:16] != b"IHDR":
        raise ValueError(f"invalid PNG generated for size {size}")
    width, height = struct.unpack(">II", data[16:24])
    if width != size or height != size:
        raise ValueError(f"expected {size}x{size} PNG, got {width}x{height}")
    return data


def pack_icns(png_by_size: dict[int, bytes]) -> bytes:
    chunks = []
    for ostype, size in ICNS_SLOTS:
        payload = png_by_size[size]
        chunks.append(struct.pack(">4sI", ostype, 8 + len(payload)) + payload)
    body = b"".join(chunks)
    return struct.pack(">4sI", b"icns", 8 + len(body)) + body


def build_icns(svg: Path, out: Path) -> None:
    if shutil.which("convert") is None:
        raise SystemExit("build-macos-icns: ImageMagick `convert` not found in PATH")
    if not svg.is_file():
        raise SystemExit(f"build-macos-icns: SVG not found: {svg}")

    unique_sizes = sorted({size for _, size in ICNS_SLOTS})
    with tempfile.TemporaryDirectory(prefix="dropterm-icns-") as tmp_dir:
        tmp = Path(tmp_dir)
        png_by_size = {
            size: rasterize_png(svg, size, tmp / f"icon-{size}.png")
            for size in unique_sizes
        }

    icns_bytes = pack_icns(png_by_size)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(icns_bytes)


def main() -> None:
    parser = argparse.ArgumentParser(description="Build macOS DropTerm.icns from SVG.")
    parser.add_argument("--svg", type=Path, default=DEFAULT_SVG)
    parser.add_argument("--out", type=Path, default=DEFAULT_OUT)
    args = parser.parse_args()
    build_icns(args.svg, args.out)


if __name__ == "__main__":
    main()
