# Renders the Rustify mark (assets/logo.png, icon.png, icon.ico).
# Usage: python3 tools/make_logo.py assets   (needs Pillow)
import sys
from PIL import Image, ImageDraw
def mark(size):
    S = size * 4  # supersample
    img = Image.new("RGBA", (S, S), (0, 0, 0, 0))
    grad = Image.new("RGBA", (S, S))
    a, b = (0x4f, 0xc3, 0xf7), (0x1e, 0x6b, 0xe5)
    px = grad.load()
    for y in range(S):
        for x in range(S):
            t = min(1, max(0, (x + y) / (2 * S)))
            t = t * t * (3 - 2 * t)
            px[x, y] = tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3)) + (255,)
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).ellipse((0, 0, S - 1, S - 1), fill=255)
    img.paste(grad, (0, 0), mask)
    d = ImageDraw.Draw(img)
    heights = [0.30, 0.56, 0.80, 0.56, 0.30]
    bw = S * 0.085; gap = S * 0.045
    total = 5 * bw + 4 * gap
    x0 = (S - total) / 2
    for i, h in enumerate(heights):
        hh = S * h * 0.62
        x = x0 + i * (bw + gap)
        d.rounded_rectangle((x, S / 2 - hh / 2, x + bw, S / 2 + hh / 2), radius=bw / 2, fill=(255, 255, 255, 255))
    return img.resize((size, size), Image.LANCZOS)
big = mark(512)
big.save(sys.argv[1] + "/logo.png")
mark(256).save(sys.argv[1] + "/icon.png")
big.save(sys.argv[1] + "/icon.ico", sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
