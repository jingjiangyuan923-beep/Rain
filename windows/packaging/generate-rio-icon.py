#!/usr/bin/env python3
"""Generate Rio's hand-crafted sumi-e calligraphic icon artwork matching Rain & Line's aesthetic.

Produces:
  - windows/packaging/RioIcon.png       (1024x1024 full-bleed artwork)
  - windows/packaging/RioIcon-badge.png (1024x1024 Windows 11 squircle badge preview)
  - windows/packaging/Rio.ico           (multi-resolution 16..256 PNG-in-ICO)
"""

import math
from pathlib import Path
import numpy as np
from PIL import Image, ImageDraw, ImageFilter


def fbm_noise(
    size: int,
    octaves=(8, 16, 32, 64, 128, 256),
    weights=(0.30, 0.25, 0.20, 0.13, 0.08, 0.04),
    seed: int = 42,
) -> np.ndarray:
    rng = np.random.default_rng(seed)
    acc = np.zeros((size, size), dtype=np.float32)
    for freq, w in zip(octaves, weights):
        grid = rng.random((freq, freq), dtype=np.float32)
        up = (
            np.array(
                Image.fromarray((grid * 255).astype(np.uint8), mode="L").resize(
                    (size, size), Image.Resampling.BICUBIC
                ),
                dtype=np.float32,
            )
            / 255.0
        )
        acc += up * w
    acc = (acc - acc.min()) / (acc.max() - acc.min() + 1e-6)
    return acc


def make_washi_paper(size: int = 1024) -> Image.Image:
    """Luminous pale river-sky blue handmade washi paper matching RainIcon.jpg & LineIcon.png."""
    y, x = np.mgrid[0:size, 0:size].astype(np.float32) / float(size)

    # Crisp luminous pale azure/sky-river paper (#CBE7FF .. #DAF0FF) — harmonious sibling of Rain & Line
    base_r = 200.0 + 14.0 * (1.0 - y) + 5.0 * (1.0 - x)
    base_g = 231.0 + 10.0 * (1.0 - y) + 5.0 * (1.0 - x)
    base_b = 250.0 + 4.0 * (1.0 - y)

    broad = fbm_noise(size, octaves=(5, 10, 20, 40), weights=(0.34, 0.30, 0.22, 0.14), seed=7)
    fine = fbm_noise(size, octaves=(64, 128, 256, 512), weights=(0.32, 0.30, 0.22, 0.16), seed=19)

    gx = np.roll(broad, -2, axis=1) - np.roll(broad, 2, axis=1)
    gy = np.roll(broad, -2, axis=0) - np.roll(broad, 2, axis=0)
    ridge = np.clip((gx * 0.7 + gy * 0.7) * 4.5, -1.0, 1.0)

    # Delicate cotton/mulberry fibers
    fibers = Image.new("L", (size, size), 128)
    fd = ImageDraw.Draw(fibers)
    rng = np.random.default_rng(101)
    for _ in range(1100):
        x0 = rng.uniform(0, size)
        y0 = rng.uniform(0, size)
        angle = rng.uniform(0, math.tau)
        length = rng.uniform(10, 48)
        cx = x0 + math.cos(angle + rng.uniform(-0.35, 0.35)) * length * 0.5
        cy = y0 + math.sin(angle + rng.uniform(-0.35, 0.35)) * length * 0.5
        x1 = x0 + math.cos(angle) * length
        y1 = y0 + math.sin(angle) * length
        tone = int(128 + rng.choice([-1, 1]) * rng.integers(8, 22))
        fd.line([(x0, y0), (cx, cy), (x1, y1)], fill=tone, width=int(rng.integers(1, 3)))
    fibers = fibers.filter(ImageFilter.GaussianBlur(radius=0.7))
    fiber_arr = (np.array(fibers, dtype=np.float32) - 128.0) / 128.0

    delta = (broad - 0.5) * 11.0 + (fine - 0.5) * 9.0 + ridge * 6.5 + fiber_arr * 8.0

    r = np.clip(base_r + delta * 0.85, 0, 255)
    g = np.clip(base_g + delta * 0.90, 0, 255)
    b = np.clip(base_b + delta * 0.65, 0, 255)
    rgb = np.stack([r, g, b], axis=-1).astype(np.uint8)
    return Image.fromarray(rgb, mode="RGB").convert("RGBA")


def eval_cubic(p0, p1, p2, p3, t: np.ndarray) -> np.ndarray:
    u = 1.0 - t
    return (
        (u ** 3)[:, None] * p0
        + (3 * u ** 2 * t)[:, None] * p1
        + (3 * u * t ** 2)[:, None] * p2
        + (t ** 3)[:, None] * p3
    )


def sample_polyline(segments, samples_per_seg: int = 180):
    pts = []
    for i, (p0, p1, p2, p3) in enumerate(segments):
        t = np.linspace(0.0, 1.0, samples_per_seg, endpoint=(i == len(segments) - 1))
        pts.append(
            eval_cubic(
                np.array(p0, float),
                np.array(p1, float),
                np.array(p2, float),
                np.array(p3, float),
                t,
            )
        )
    pts = np.vstack(pts)
    diffs = np.gradient(pts, axis=0)
    norms = np.linalg.norm(diffs, axis=1, keepdims=True) + 1e-6
    tangents = diffs / norms
    normals = np.stack([-tangents[:, 1], tangents[:, 0]], axis=1)
    ds = np.linalg.norm(np.diff(pts, axis=0), axis=1)
    s = np.concatenate([[0.0], np.cumsum(ds)])
    u = s / (s[-1] + 1e-6)
    return pts, tangents, normals, u


def paint_sumi_stroke(
    ink_canvas: np.ndarray,
    segments,
    base_width: float,
    width_profile,
    bristle_count: int = 56,
    core_ratio: float = 0.72,
    dryness_start: float = 0.35,
    dryness_end: float = 0.75,
    seed: int = 1,
) -> None:
    """Paint authentic sumi-e ink stroke: rich velvety black core + feathered dry-brush edges & tips."""
    rng = np.random.default_rng(seed)
    H, W = ink_canvas.shape
    pts, tangents, normals, u = sample_polyline(segments, samples_per_seg=180)
    n = len(pts)
    widths = np.array([base_width * width_profile(ui) for ui in u], dtype=np.float32)

    layer = Image.new("L", (W, H), 0)
    draw = ImageDraw.Draw(layer)

    # 1) Rich solid ink core (covers inner ~72% of stroke, fading gracefully into dry brush at start/end)
    for k in range(0, n, 2):
        uk = u[k]
        if uk < 0.045 * dryness_start or uk > 1.0 - 0.14 * dryness_end:
            continue
        # Smooth core width fade near very start/end so dry bristles dominate the tips
        end_fade = 1.0
        if uk < 0.12 and dryness_start > 0.1:
            end_fade = min(end_fade, 0.55 + 0.45 * (uk / 0.12))
        if uk > 0.78 and dryness_end > 0.2:
            t_tail = (uk - 0.78) / 0.22
            end_fade = min(end_fade, max(0.12, 1.0 - t_tail * dryness_end * 0.95))
        r = widths[k] * 0.5 * core_ratio * end_fade
        if r >= 1.2:
            cx, cy = float(pts[k, 0]), float(pts[k, 1])
            alpha = int(np.clip(252 * min(1.0, end_fade * 1.15), 90, 255))
            draw.ellipse((cx - r, cy - r, cx + r, cy + r), fill=alpha)

    # 2) Outer & tip multi-bristle dry-brush fibers (gives unmistakable Rain/Line bristle-drag edges!)
    offsets = np.linspace(-1.0, 1.0, bristle_count) + rng.uniform(-0.04, 0.04, bristle_count)
    edge_dist = np.abs(offsets)

    for b_idx in range(bristle_count):
        off_norm = offsets[b_idx]
        ed = edge_dist[b_idx]
        u_start = rng.uniform(0.0, 0.03 + 0.065 * ed)
        u_end = 1.0 - rng.uniform(0.0, 0.025 + 0.085 * ed)
        dry_phase = rng.uniform(0.0, math.tau)
        dry_freq = rng.uniform(7.0, 22.0)
        wander = np.sin(u * rng.uniform(3.0, 9.0) + rng.uniform(0, math.tau)) * (0.035 + 0.05 * ed)

        b_pts = pts + normals * ((off_norm + wander) * widths * 0.53)[:, None]
        bristle_px = max(1.4, base_width * (0.058 - 0.022 * ed) * rng.uniform(0.85, 1.25))

        prev = None
        for k in range(0, n, 2):
            uk = u[k]
            if uk < u_start or uk > u_end:
                prev = None
                continue
            dry_level = 0.0
            if uk < 0.16:
                dry_level = max(dry_level, dryness_start * ((0.16 - uk) / 0.16) * (0.35 + 0.95 * ed))
            if uk > 0.65:
                dry_level = max(dry_level, dryness_end * ((uk - 0.65) / 0.35) * (0.28 + 1.0 * ed))
            # Outer rim bristles also occasionally skip on rough paper tooth
            if ed > 0.78:
                dry_level = max(dry_level, (ed - 0.78) * 1.45)

            streak_wave = 0.5 + 0.5 * math.sin(uk * dry_freq + dry_phase)
            if dry_level > 0.22 and streak_wave < dry_level:
                prev = None
                continue

            alpha = int(np.clip((1.0 - 0.38 * dry_level) * (1.0 - 0.16 * ed) * 255, 85, 255))
            cur = (float(b_pts[k, 0]), float(b_pts[k, 1]))
            if prev is not None:
                lw = max(1, int(round(bristle_px * width_profile(uk))))
                draw.line([prev, cur], fill=alpha, width=lw)
            prev = cur

    layer = layer.filter(ImageFilter.GaussianBlur(radius=0.5))
    arr = np.array(layer, dtype=np.float32) / 255.0
    np.maximum(ink_canvas, arr, out=ink_canvas)


def paint_rio_calligraphy(size: int = 1024) -> np.ndarray:
    """Paint bold, velvety black sumi-e 'Rio' calligraphy echoing RainIcon.jpg & LineIcon.png."""
    ink = np.zeros((size, size), dtype=np.float32)
    s = size / 1000.0
    P = lambda x, y: (x * s, y * s)

    # 1. Capital 'R' — bold forward-leaning stem + generous bowl + energetic kicking leg
    # 1a. Stem with subtle calligraphic entry flare & tapered dry-brush foot
    paint_sumi_stroke(
        ink,
        [
            (P(136, 305), P(176, 240), P(228, 204), P(268, 202)),
            (P(268, 202), P(242, 348), P(188, 562), P(130, 774)),
        ],
        base_width=94 * s,
        width_profile=lambda u: 0.56 + 0.52 * math.sin(min(1.0, u * 1.18) * math.pi * 0.72)
        if u < 0.84
        else max(0.36, 1.0 - (u - 0.84) * 3.8),
        bristle_count=58,
        core_ratio=0.74,
        dryness_start=0.45,
        dryness_end=0.80,
        seed=11,
    )

    # 1b. Upper bowl of 'R' — dynamic sweeping arch back into the waist
    paint_sumi_stroke(
        ink,
        [
            (P(198, 248), P(332, 162), P(512, 166), P(530, 294)),
            (P(530, 294), P(546, 412), P(426, 496), P(238, 514)),
        ],
        base_width=88 * s,
        width_profile=lambda u: 0.62 + 0.46 * math.sin(u * math.pi)
        if u < 0.88
        else max(0.45, 0.82 - (u - 0.88) * 2.5),
        bristle_count=54,
        core_ratio=0.74,
        dryness_start=0.35,
        dryness_end=0.30,
        seed=23,
    )

    # 1c. Kicking leg of 'R' — bold diagonal sweep ending with a lively flick
    paint_sumi_stroke(
        ink,
        [
            (P(264, 496), P(332, 546), P(408, 650), P(482, 756)),
            (P(482, 756), P(504, 784), P(524, 796), P(548, 786)),
        ],
        base_width=86 * s,
        width_profile=lambda u: 0.78 + 0.26 * math.sin(u * math.pi * 0.85)
        if u < 0.78
        else max(0.26, 0.90 - (u - 0.78) * 2.9),
        bristle_count=54,
        core_ratio=0.74,
        dryness_start=0.18,
        dryness_end=0.76,
        seed=37,
    )

    # 2. Lowercase 'i' — crisp slanted stem with subtle hook + iconic tilted brush dot
    paint_sumi_stroke(
        ink,
        [
            (P(646, 434), P(624, 526), P(596, 636), P(590, 706)),
            (P(590, 706), P(588, 738), P(616, 746), P(654, 718)),
        ],
        base_width=70 * s,
        width_profile=lambda u: 0.82 + 0.22 * math.sin(u * math.pi)
        if u < 0.80
        else max(0.32, 0.84 - (u - 0.80) * 2.4),
        bristle_count=46,
        core_ratio=0.72,
        dryness_start=0.35,
        dryness_end=0.62,
        seed=53,
    )

    # Tilted oval ink dot over 'i' (clean separation from R's bowl)
    paint_sumi_stroke(
        ink,
        [
            (P(648, 314), P(668, 288), P(702, 274), P(724, 284)),
        ],
        base_width=72 * s,
        width_profile=lambda u: 0.66 + 0.44 * math.sin(u * math.pi),
        bristle_count=42,
        core_ratio=0.74,
        dryness_start=0.28,
        dryness_end=0.45,
        seed=67,
    )

    # 3. Lowercase 'o' — smooth, bold, continuous calligraphic oval (closed seamlessly at top-right)
    paint_sumi_stroke(
        ink,
        [
            (P(842, 444), P(764, 418), P(694, 498), P(684, 608)),
            (P(684, 608), P(674, 714), P(748, 756), P(826, 704)),
            (P(826, 704), P(898, 654), P(914, 520), P(842, 444)),
        ],
        base_width=68 * s,
        width_profile=lambda u: 0.76 + 0.28 * abs(math.sin(u * math.pi * 1.5)),
        bristle_count=48,
        core_ratio=0.72,
        dryness_start=0.22,
        dryness_end=0.32,
        seed=83,
    )

    # 4. Graceful tapered dry-brush river flourish cleanly beneath the word (no collision!)
    paint_sumi_stroke(
        ink,
        [
            (P(168, 846), P(385, 818), P(640, 814), P(886, 834)),
        ],
        base_width=28 * s,
        width_profile=lambda u: (0.42 + 0.68 * math.sin(u * math.pi * 0.60))
        * max(0.14, 1.0 - max(0.0, u - 0.50) * 1.85),
        bristle_count=38,
        core_ratio=0.52,
        dryness_start=0.38,
        dryness_end=0.95,
        seed=97,
    )

    return np.clip(ink, 0.0, 1.0)


def composite_ink_on_paper(paper: Image.Image, ink_alpha: np.ndarray) -> Image.Image:
    size = paper.size[0]
    paper_arr = np.array(paper.convert("RGB"), dtype=np.float32)

    # Authentic sumi-e ink granulation (subtle organic watercolor texture inside deep charcoal-black)
    ink_grain = fbm_noise(size, octaves=(16, 48, 128, 256), weights=(0.30, 0.30, 0.25, 0.15), seed=211)
    effective_alpha = np.clip(ink_alpha * (0.96 + 0.12 * ink_grain), 0.0, 1.0)
    effective_alpha = np.clip(np.power(effective_alpha, 0.80), 0.0, 1.0)

    # Deep velvety sumi-e ink (#0F1114 .. #22262C) matching RainIcon.jpg & LineIcon.png
    ink_r = 14.0 + ink_grain * 18.0
    ink_g = 16.0 + ink_grain * 20.0
    ink_b = 19.0 + ink_grain * 22.0
    ink_rgb = np.stack([ink_r, ink_g, ink_b], axis=-1)

    a = effective_alpha[:, :, None]
    out_rgb = paper_arr * (1.0 - a) + ink_rgb * a
    return Image.fromarray(np.clip(out_rgb, 0, 255).astype(np.uint8), mode="RGB").convert("RGBA")


def main() -> None:
    pkg = Path(__file__).resolve().parent
    paper = make_washi_paper(1024)
    ink = paint_rio_calligraphy(1024)
    art = composite_ink_on_paper(paper, ink)
    out_art = pkg / "RioIcon.png"
    art.save(out_art, format="PNG", optimize=True)
    print(f"[OK] Generated master artwork: {out_art}")

    import importlib.util
    spec = importlib.util.spec_from_file_location("make_ico", pkg / "make-ico.py")
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    mod.main()


if __name__ == "__main__":
    main()
