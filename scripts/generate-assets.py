#!/usr/bin/env python3
"""Generates JABAZ Queue Joiner PNG/ICO icons for Windows Tauri, System Tray, and Android."""
from pathlib import Path
from PIL import Image, ImageDraw
import math

ROOT = Path(__file__).resolve().parent.parent
ASSETS_ICONS = ROOT / "assets" / "icons"
TAURI_ICONS = ROOT / "apps" / "desktop" / "src-tauri" / "icons"
ANDROID_RES = ROOT / "apps" / "android" / "app" / "src" / "main" / "res"

ASSETS_ICONS.mkdir(parents=True, exist_ok=True)
TAURI_ICONS.mkdir(parents=True, exist_ok=True)


def draw_closed_polygon_stroke(draw: ImageDraw.ImageDraw, pts, color, width: int):
    n = len(pts)
    r = width / 2.0
    for i in range(n):
        p1 = pts[i]
        p2 = pts[(i + 1) % n]
        draw.line([p1, p2], fill=color, width=width)
        draw.ellipse([p1[0] - r, p1[1] - r, p1[0] + r, p1[1] + r], fill=color)


def draw_jabaz_icon(size: int, accent_override=None, rounded=True) -> Image.Image:
    scale = 4
    s = size * scale
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))

    margin = int(s * 0.045) if rounded else 0
    radius = int(s * 0.22) if rounded else 0

    bg = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    bg_draw = ImageDraw.Draw(bg)
    for y in range(s):
        t = y / max(s - 1, 1)
        r = int(28 * (1 - t) + 6 * t)
        g = int(12 * (1 - t) + 4 * t)
        b = int(58 * (1 - t) + 14 * t)
        bg_draw.line([(0, y), (s, y)], fill=(r, g, b, 255))

    mask = Image.new("L", (s, s), 0)
    mask_draw = ImageDraw.Draw(mask)
    mask_draw.rounded_rectangle([margin, margin, s - margin, s - margin], radius=radius, fill=255)
    img = Image.composite(bg, img, mask)
    draw = ImageDraw.Draw(img)

    border_col = (168, 85, 247, 140) if not accent_override else (*accent_override, 190)
    draw.rounded_rectangle(
        [margin + int(s * 0.008), margin + int(s * 0.008), s - margin - int(s * 0.008), s - margin - int(s * 0.008)],
        radius=max(1, radius - int(s * 0.01)),
        outline=border_col,
        width=max(2, int(s * 0.012)),
    )

    cx, cy = s / 2.0, s / 2.0
    hex_r = s * 0.36
    hex_pts = [
        (cx + hex_r * math.cos(math.radians(60 * i - 90)), cy + hex_r * math.sin(math.radians(60 * i - 90)))
        for i in range(6)
    ]
    draw_closed_polygon_stroke(draw, hex_pts, (168, 85, 247, 235), max(2, int(s * 0.028)))

    inner_r = s * 0.30
    inner_pts = [
        (cx + inner_r * math.cos(math.radians(60 * i - 90)), cy + inner_r * math.sin(math.radians(60 * i - 90)))
        for i in range(6)
    ]
    cyan_col = accent_override if accent_override else (34, 211, 238)
    draw_closed_polygon_stroke(draw, inner_pts, (*cyan_col, 150), max(1, int(s * 0.01)))

    # Stylized J core positioned cleanly inside inner hexagon
    j_col = (192, 132, 252, 255)
    stem_w = s * 0.088
    stem_x1 = cx + s * 0.02
    stem_x2 = stem_x1 + stem_w
    top_y = s * 0.315
    bot_y = s * 0.585
    draw.rectangle([stem_x1, top_y + s * 0.04, stem_x2, bot_y], fill=j_col)

    hook_box = [cx - s * 0.16, s * 0.455, stem_x2, s * 0.685]
    draw.arc(hook_box, start=0, end=162, fill=j_col, width=max(3, int(stem_w)))

    # Cyan top cap bar + chevron inside hexagon
    bar_pts = [
        (cx - s * 0.09, top_y),
        (cx + s * 0.145, top_y),
        (cx + s * 0.108, top_y + s * 0.072),
        (cx - s * 0.09, top_y + s * 0.072),
    ]
    draw.polygon(bar_pts, fill=(*cyan_col, 255))

    chev_pts = [
        (cx + s * 0.135, cy - s * 0.04),
        (cx + s * 0.21, cy + s * 0.005),
        (cx + s * 0.135, cy + s * 0.05),
    ]
    draw.polygon(chev_pts, fill=(*cyan_col, 255))

    dot_r = s * 0.026
    dot_cx, dot_cy = cx + s * 0.165, cy + s * 0.115
    draw.ellipse([dot_cx - dot_r, dot_cy - dot_r, dot_cx + dot_r, dot_cy + dot_r], fill=(*cyan_col, 255))

    return img.resize((size, size), Image.Resampling.LANCZOS)


def main():
    base_512 = draw_jabaz_icon(512)
    base_512.save(ASSETS_ICONS / "jabaz-512.png")
    base_512.resize((256, 256), Image.Resampling.LANCZOS).save(TAURI_ICONS / "icon.png")
    base_512.resize((128, 128), Image.Resampling.LANCZOS).save(TAURI_ICONS / "128x128.png")
    base_512.resize((256, 256), Image.Resampling.LANCZOS).save(TAURI_ICONS / "128x128@2x.png")
    base_512.resize((32, 32), Image.Resampling.LANCZOS).save(TAURI_ICONS / "32x32.png")

    ico_sizes = [(16, 16), (24, 24), (32, 32), (48, 48), (64, 64), (128, 128), (256, 256)]
    base_512.save(TAURI_ICONS / "icon.ico", format="ICO", sizes=ico_sizes)
    base_512.save(ASSETS_ICONS / "jabaz.ico", format="ICO", sizes=ico_sizes)

    draw_jabaz_icon(64, accent_override=(16, 185, 129)).save(TAURI_ICONS / "tray-active.png")
    draw_jabaz_icon(64, accent_override=(34, 211, 238)).save(TAURI_ICONS / "tray-idle.png")
    draw_jabaz_icon(64, accent_override=(245, 158, 11)).save(TAURI_ICONS / "tray-alert.png")

    android_densities = {
        "mipmap-mdpi": 48,
        "mipmap-hdpi": 72,
        "mipmap-xhdpi": 96,
        "mipmap-xxhdpi": 144,
        "mipmap-xxxhdpi": 192,
    }
    for folder, px in android_densities.items():
        d = ANDROID_RES / folder
        d.mkdir(parents=True, exist_ok=True)
        icon_px = draw_jabaz_icon(px)
        icon_px.save(d / "ic_launcher.png")
        icon_px.save(d / "ic_launcher_round.png")

    print("Regenerated JABAZ icons cleanly.")


if __name__ == "__main__":
    main()
