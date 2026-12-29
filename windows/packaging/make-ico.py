#!/usr/bin/env python3
"""Convert windows/packaging/RioIcon.png into a polished multi-resolution Windows 11 Rio.ico.

Applies the same squircle silhouette, subtle drop shadow, and luminous white inner rim
used by Rain/Line (scripts/Icon.swift), tuned with crisp Windows 11 margins so the icon
looks bold and balanced on Windows 11 Desktop, Taskbar, Explorer, and Alt-Tab.
"""

import io
import struct
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter


def render_master_squircle(src_path: Path, size: int = 1024) -> Image.Image:
    src = Image.open(src_path).convert("RGBA")
    # Center-crop square if needed
    w, h = src.size
    side = min(w, h)
    if w != h:
        left = (w - side) // 2
        top = (h - side) // 2
        src = src.crop((left, top, left + side, top + side))

    # Windows 11 icons fill ~92% of the tile so they match Edge / Explorer / Terminal scale
    pad = int(round(size * 0.045))
    box_size = size - 2 * pad
    radius = int(round(box_size * 0.225))
    box = (pad, pad, pad + box_size, pad + box_size)

    src_resized = src.resize((box_size, box_size), Image.Resampling.LANCZOS)

    # Anti-aliased 4x supersampled rounded-rectangle mask
    ss = 4
    mask_hi = Image.new("L", (size * ss, size * ss), 0)
    d = ImageDraw.Draw(mask_hi)
    d.rounded_rectangle(
        (box[0] * ss, box[1] * ss, box[2] * ss, box[3] * ss),
        radius=radius * ss,
        fill=255,
    )
    mask = mask_hi.resize((size, size), Image.Resampling.LANCZOS)

    # Subtle bottom drop shadow (like Rain/Line's Icon.swift)
    canvas = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    shadow = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    shadow_alpha = mask.point(lambda a: int(a * 0.24))
    shadow.paste((0, 0, 0, 255), (0, int(round(size * 0.012))), shadow_alpha)
    shadow = shadow.filter(ImageFilter.GaussianBlur(radius=size * 0.018))
    canvas.alpha_composite(shadow)

    # Clipped artwork tile
    tile_layer = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    tile_layer.paste(src_resized, (pad, pad))
    tile_layer.putalpha(mask)
    canvas.alpha_composite(tile_layer)

    # Crisp subtle white inner rim highlight (mirrors Icon.swift's white 0.52 stroke)
    rim_hi = Image.new("RGBA", (size * ss, size * ss), (0, 0, 0, 0))
    dr = ImageDraw.Draw(rim_hi)
    inset = 3 * ss
    dr.rounded_rectangle(
        (box[0] * ss + inset, box[1] * ss + inset, box[2] * ss - inset, box[3] * ss - inset),
        radius=max(1, radius * ss - inset),
        outline=(255, 255, 255, 132),
        width=6 * ss,
    )
    rim = rim_hi.resize((size, size), Image.Resampling.LANCZOS)
    rim_clipped = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    rim_clipped.paste(rim, (0, 0), mask)
    canvas.alpha_composite(rim_clipped)

    return canvas


def write_png_ico(master: Image.Image, out_ico: Path, sizes=(16, 24, 32, 48, 64, 128, 256)) -> None:
    png_blobs = []
    for s in sizes:
        resized = master.resize((s, s), Image.Resampling.LANCZOS)
        buf = io.BytesIO()
        resized.save(buf, format="PNG", optimize=True)
        png_blobs.append((s, buf.getvalue()))

    # Standard Windows ICONDIR + ICONDIRENTRY array with PNG payloads (supported Vista..Win11)
    header = struct.pack("<HHH", 0, 1, len(png_blobs))
    offset = 6 + 16 * len(png_blobs)
    entries = []
    for s, blob in png_blobs:
        dim = 0 if s >= 256 else s
        entries.append(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)

    with open(out_ico, "wb") as f:
        f.write(header)
        for e in entries:
            f.write(e)
        for _, blob in png_blobs:
            f.write(blob)


def main() -> None:
    pkg = Path(__file__).resolve().parent
    src = pkg / "RioIcon.png"
    out_ico = pkg / "Rio.ico"
    out_preview = pkg / "RioIcon-badge.png"
    if not src.is_file():
        print(f"[ERROR] Source artwork not found: {src}", file=sys.stderr)
        sys.exit(1)

    master = render_master_squircle(src, 1024)
    master.save(out_preview, format="PNG", optimize=True)
    write_png_ico(master, out_ico)
    print(f"[OK] Generated {out_ico} ({out_ico.stat().st_size} bytes) and preview {out_preview}")


if __name__ == "__main__":
    main()
