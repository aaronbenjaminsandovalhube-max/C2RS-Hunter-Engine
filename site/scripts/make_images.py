#!/usr/bin/env python3
"""Make the site's web images from the screenshots committed in assets/.

Writes site/static/img/ (committed, so CI needs no image tools):
  hero.webp                 home page hero, from assets/banner1.webp
  shot-*.webp               feature screenshots, from assets/features/
  platform-*.webp           one per platform, from assets/platform-comparison/
  og.jpg                    1200x630 link-preview card (Discord, Slack, Reddit...)
  favicon-32.png, apple-touch-icon.png, favicon.ico   from the C2RS brand chip
                            (favicon.svg is hand-written next to them)

Needs Pillow. Run again after changing a source screenshot:
  python3 site/scripts/make_images.py
"""
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SITE = Path(__file__).resolve().parents[1]
REPO = SITE.parent
ASSETS = REPO / "assets"
OUT = SITE / "static" / "img"

BG = (13, 17, 23)
RUST = (224, 108, 58)
TEXT = (230, 237, 243)
MUTED = (160, 170, 182)

FONT_DIRS = ["/usr/share/fonts", "/usr/local/share/fonts", str(Path.home() / ".fonts"),
             "/Library/Fonts", "/System/Library/Fonts", "C:/Windows/Fonts"]


def font(names: list[str], size: int) -> ImageFont.FreeTypeFont:
    for d in FONT_DIRS:
        for name in names:
            for p in Path(d).rglob(name) if Path(d).exists() else []:
                return ImageFont.truetype(str(p), size)
    return ImageFont.load_default(size)


SANS_BOLD = ["Inter-Bold.otf", "Inter-Bold.ttf", "DejaVuSans-Bold.ttf", "arialbd.ttf"]
SANS = ["Inter-Regular.otf", "Inter-Regular.ttf", "DejaVuSans.ttf", "arial.ttf"]
MONO_BOLD = ["JetBrainsMono-Bold.ttf", "DejaVuSansMono-Bold.ttf", "consolab.ttf"]


def fit(im: Image.Image, w: int, h: int, cx: float = 0.5) -> Image.Image:
    """Scale to cover w x h, then crop around horizontal centre cx (0..1)."""
    s = max(w / im.width, h / im.height)
    im = im.resize((round(im.width * s), round(im.height * s)), Image.LANCZOS)
    left = min(max(round(im.width * cx - w / 2), 0), im.width - w)
    top = (im.height - h) // 2
    return im.crop((left, top, left + w, top + h))


def webp(src: Path, dst: str, w: int, h: int | None = None, q: int = 72, cx: float = 0.5) -> None:
    im = Image.open(src).convert("RGB")
    im = fit(im, w, h, cx) if h else im.resize((w, round(im.height * w / im.width)), Image.LANCZOS)
    im.save(OUT / dst, "WEBP", quality=q, method=6)


def scanlines(im: Image.Image, alpha: int = 34) -> Image.Image:
    over = Image.new("RGBA", im.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(over)
    for y in range(0, im.height, 3):
        d.line([(0, y), (im.width, y)], fill=(0, 0, 0, alpha))
    return Image.alpha_composite(im.convert("RGBA"), over)


def og_card() -> None:
    w, h, iw = 1200, 630, 720
    im = Image.new("RGBA", (w, h), BG + (255,))
    # The screenshot fills the right side and fades into the dark panel on the left.
    shot = fit(Image.open(ASSETS / "features" / "predation.webp").convert("RGB"), iw, h, cx=0.46).convert("RGBA")
    mask = Image.new("L", (iw, h), 255)
    md = ImageDraw.Draw(mask)
    for x in range(260):
        md.line([(x, 0), (x, h)], fill=int(255 * (x / 260) ** 1.6))
    im.paste(shot, (w - iw, 0), mask)
    im = scanlines(im)
    d = ImageDraw.Draw(im)
    x, y = 64, 170
    chip = font(MONO_BOLD, 30)
    tw = d.textlength("C2RS", font=chip)
    d.rounded_rectangle([x, y, x + tw + 36, y + 54], radius=8, fill=(58, 33, 24, 255), outline=RUST, width=2)
    d.text((x + 18, y + 9), "C2RS", font=chip, fill=RUST)
    d.text((x, y + 80), "Hunter Engine", font=font(SANS_BOLD, 72), fill=TEXT)
    d.text((x, y + 176), "Carnivores 2, rebuilt in Rust.", font=font(SANS, 34), fill=TEXT)
    d.text((x, y + 228), "PC · 3DS · Wii U · Android", font=font(SANS, 26), fill=MUTED)
    d.text((x, y + 266), "Mods combined from one recipe", font=font(SANS, 26), fill=MUTED)
    d.rectangle([0, h - 6, w, h], fill=RUST)
    im.convert("RGB").save(OUT / "og.jpg", "JPEG", quality=84, optimize=True, progressive=True)


def icon(size: int) -> Image.Image:
    s = size * 4  # draw large, then downsample for clean edges
    im = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    pad = round(s * 0.04)
    d.rounded_rectangle([pad, pad, s - pad, s - pad], radius=round(s * 0.2),
                        fill=(36, 22, 17, 255), outline=RUST, width=max(4, round(s * 0.06)))
    f = font(MONO_BOLD, round(s * 0.5))
    box = d.textbbox((0, 0), "C2", font=f)
    d.text(((s - (box[2] - box[0])) / 2 - box[0], (s - (box[3] - box[1])) / 2 - box[1]), "C2", font=f, fill=RUST)
    return im.resize((size, size), Image.LANCZOS)


def main() -> None:
    OUT.mkdir(parents=True, exist_ok=True)
    webp(ASSETS / "banner1.webp", "hero.webp", 1600, 500, q=70)
    webp(ASSETS / "features" / "predation.webp", "shot-predation.webp", 960, 540, q=72, cx=0.45)
    webp(ASSETS / "features" / "night-vision.webp", "shot-night-vision.webp", 960, 540, q=72)
    for p in ("pc", "android", "3ds", "wiiu"):
        webp(ASSETS / "platform-comparison" / f"{p}.png", f"platform-{p}.webp", 640, 360, q=72)
    og_card()
    icon(32).save(OUT / "favicon-32.png")
    icon(180).save(OUT / "apple-touch-icon.png")
    icon(48).save(SITE / "static" / "favicon.ico", sizes=[(16, 16), (32, 32), (48, 48)])
    for f in sorted(OUT.iterdir()):
        print(f"{f.name:28} {f.stat().st_size // 1024:>4} KB")


if __name__ == "__main__":
    main()
