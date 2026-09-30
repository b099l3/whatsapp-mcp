#!/usr/bin/env python3
"""Install WhatsApp branding into a local Executor source distribution.

Run the web build afterwards. This does not replace the signed WhatsApp reader.
"""
import argparse
import json
from pathlib import Path


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    args = parser.parse_args()
    root = Path(__file__).resolve().parent.parent
    icon = (root / "assets/whatsapp-dark.data-uri").read_text().strip()
    ui = args.source / "packages/ui/src/implementation/dashboard/common.tsx"
    bridge = args.source / "local-mcp-bridge.mjs"
    text = ui.read_text()
    old_ui = 'const source = normalized === "executor" ? "/favicon.png" : faviconUrl(domain, size);'
    new_ui = '''const source =
    normalized === "whatsapp" || normalized === "whatsapp v2"
      ? whatsappIcon
      : normalized === "executor"
        ? "/favicon.png"
        : faviconUrl(domain, size);'''
    if 'import { whatsappIcon }' not in text:
        if old_ui not in text:
            raise SystemExit("Executor icon component changed; review it before applying.")
        text = 'import { whatsappIcon } from "./whatsapp-icon.ts";\n' + text.replace(old_ui, new_ui)
    bridge_text = bridge.read_text()
    old_bridge = "{ name: `executor-v2-${path.split('/')[1]}`, version: '1.0.0' }"
    if 'import { whatsappServerInfo }' not in bridge_text:
        if old_bridge not in bridge_text:
            raise SystemExit("Executor bridge changed; review it before applying.")
        bridge_text = "import { whatsappServerInfo } from './whatsapp-branding.mjs';\n" + bridge_text.replace(
            old_bridge, "path === '/whatsapp/mcp' ? whatsappServerInfo : " + old_bridge)
    # Validate both patch targets before writing either one.
    (ui.parent / "whatsapp-icon.ts").write_text(
        "// Standalone logo extracted from WhatsApp macOS assets, in WhatsApp green.\n"
        + "export const whatsappIcon = " + json.dumps(icon) + ";\n")
    info = {"name": "whatsapp-local", "title": "WhatsApp", "version": "0.2.0",
            "icons": [{"src": icon, "mimeType": "image/png", "sizes": ["128x128"], "theme": "dark"}]}
    (args.source / "whatsapp-branding.mjs").write_text(
        "export const whatsappServerInfo = " + json.dumps(info) + ";\n")
    ui.write_text(text)
    bridge.write_text(bridge_text)
    print("WhatsApp icon and bridge metadata installed. Rebuild Executor's web UI and restart the bridge.")


if __name__ == "__main__":
    main()
