#!/usr/bin/env python3
"""Extract WhatsApp's standalone SVG layer and render it without the app tile."""
import base64
import ctypes
import struct
import subprocess
from pathlib import Path

root = Path(__file__).resolve().parent.parent
catalog = Path("/Applications/WhatsApp.app/Contents/Resources/Assets.car").read_bytes()
# The current AppIcon_Assets/Logo rendition is image.svg, an LZVN block in an
# LZFSE stream. Bound the exact stream; decoding the remaining catalog fails.
name = catalog.index(b"image.svg\0")
start = catalog.index(b"bvxn", name, name + 1024)
length = struct.unpack_from("<I", catalog, start + 8)[0]
stream = catalog[start:start + 12 + length + 4]
if not stream.endswith(b"bvx$"):
    raise SystemExit("WhatsApp SVG compression changed; review the asset catalog.")
library = ctypes.CDLL("/usr/lib/libcompression.dylib")
decode = library.compression_decode_buffer
decode.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_void_p,
                   ctypes.c_size_t, ctypes.c_void_p, ctypes.c_int]
decode.restype = ctypes.c_size_t
buffer = ctypes.create_string_buffer(64 * 1024)
size = decode(buffer, len(buffer), stream, len(stream), None, 0x801)
svg = buffer.raw[:size].decode()
if 'viewBox="0 0 730 730"' not in svg or "fill: #fff;" not in svg:
    raise SystemExit("WhatsApp logo changed; inspect it before updating branding.")
# Preserve the original geometry; give the white icon layer the brand's green
# because it will now be displayed by itself rather than composited by macOS.
svg = svg.replace("fill: #fff;", "fill: #25d366;")
assets = root / "assets"
vector = assets / "whatsapp-dark.svg"
png = assets / "whatsapp-dark.png"
vector.write_text(svg)
subprocess.run(["swift", str(root / "scripts/extract-icon-macos.swift"),
                str(vector), str(png)], check=True)
(assets / "whatsapp-dark.data-uri").write_text(
    "data:image/png;base64," + base64.b64encode(png.read_bytes()).decode())
print("Extracted standalone WhatsApp logo with a transparent background.")
