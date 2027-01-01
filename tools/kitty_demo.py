#!/usr/bin/env python3
"""Print a small test image with the Kitty graphics protocol (chunked RGBA).

Run it inside MonkeyShell: the image appears at the cursor, semi transparent
outside the circle so the terminal background shows through.
"""
import base64
import sys

WIDTH, HEIGHT = 160, 100


def pixels():
    out = bytearray()
    for y in range(HEIGHT):
        for x in range(WIDTH):
            inside = (x - 80) ** 2 + (y - 50) ** 2 < 45 ** 2
            out += bytes((x * 255 // WIDTH, y * 255 // HEIGHT, 200, 255 if inside or x < 8 else 90))
    return bytes(out)


def main():
    data = base64.standard_b64encode(pixels()).decode()
    chunks = [data[i:i + 4096] for i in range(0, len(data), 4096)]
    for index, chunk in enumerate(chunks):
        more = 1 if index < len(chunks) - 1 else 0
        head = f"a=T,f=32,s={WIDTH},v={HEIGHT},i=7,q=2,m={more}" if index == 0 else f"m={more}"
        sys.stdout.write(f"\x1b_G{head};{chunk}\x1b\\")
    sys.stdout.write("\n")
    sys.stdout.flush()


if __name__ == "__main__":
    main()
