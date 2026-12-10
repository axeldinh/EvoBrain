"""Build the arena's photo assets (raw greyscale bytes, row by row).

Sources: scikit-image's sample data (pip download scikit-image, then the
files under skimage/data/ in the wheel), all CC0 / no copyright:
  chelsea.png  Chelsea the cat, CC0, photographer Stefan van der Walt
  coffee.png   coffee cup, CC0, photographer Rachel Michetti
  brick.png    brick wall, CC0 (cc0textures.com, Bricks25)

Run: python3 make_photos.py DIR_WITH_THOSE_FILES
Writes cat.raw and cup.raw (32x32), cup_cat_greys.raw (the cup with
exactly the cat's greys inside the disc, arrangement kept) and
bricks.raw (360x60, a 360-degree panorama: the wall tiled 6 times).
"""
import sys
from pathlib import Path
from PIL import Image

src = Path(sys.argv[1])
out = Path(__file__).parent
N = 32

def square(img, cx, cy, side):
    return img.crop((cx - side // 2, cy - side // 2, cx + side // 2, cy + side // 2))

cat = square(Image.open(src / "chelsea.png").convert("L"), 230, 150, 280).resize((N, N), Image.LANCZOS)
cup = square(Image.open(src / "coffee.png").convert("L"), 290, 200, 360).resize((N, N), Image.LANCZOS)

def disc(n):
    c = (n - 1) / 2
    return [(x - c) ** 2 + (y - c) ** 2 <= (n / 2) ** 2 for y in range(n) for x in range(n)]

def same_greys(img, ref):
    """img's pixels inside the disc take ref's disc values, by rank."""
    m = disc(N)
    a, r = list(img.tobytes()), list(ref.tobytes())
    inside = [i for i in range(N * N) if m[i]]
    order = sorted(inside, key=lambda i: (a[i], i))
    vals = sorted(r[i] for i in inside)
    outp = a[:]
    for i, v in zip(order, vals):
        outp[i] = v
    im = Image.new("L", (N, N))
    im.putdata(outp)
    return im

brick = Image.open(src / "brick.png").convert("L").resize((60, 60), Image.LANCZOS)
pano = Image.new("L", (360, 60))
for k in range(6):
    pano.paste(brick, (k * 60, 0))

for name, im in [("cat", cat), ("cup", cup), ("cup_cat_greys", same_greys(cup, cat)), ("bricks", pano)]:
    (out / f"{name}.raw").write_bytes(im.tobytes())
    im.resize((im.width * 4, im.height * 4), Image.NEAREST).save(f"/tmp/{name}_preview.png")
    print(name, im.size)
