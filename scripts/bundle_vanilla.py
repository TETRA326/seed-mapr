#!/usr/bin/env python3
"""Build a minified vanilla worldgen bundle from a misode/mcmeta `<version>-data-json` checkout.

Usage: bundle_vanilla.py <mcmeta-data-dir> <out.zip>
Only the registries Seed Mapr needs are kept; biome files are trimmed to climate + colors.
"""
import json, os, sys, zipfile

KEEP = [
    "worldgen/density_function", "worldgen/noise", "worldgen/noise_settings",
    "worldgen/structure", "worldgen/structure_set", "worldgen/biome",
    "worldgen/multi_noise_biome_source_parameter_list", "worldgen/world_preset",
    "dimension", "dimension_type", "tags/worldgen/biome", "tags/worldgen/structure",
]
BIOME_KEYS = {"temperature", "downfall", "has_precipitation", "effects", "temperature_modifier"}

def main(src, out):
    base = os.path.join(src, "data")
    n = 0
    with zipfile.ZipFile(out, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as z:
        for ns in sorted(os.listdir(base)):
            for keep in KEEP:
                root = os.path.join(base, ns, keep)
                for dp, _, files in os.walk(root):
                    for f in sorted(files):
                        if not f.endswith(".json"):
                            continue
                        p = os.path.join(dp, f)
                        with open(p, encoding="utf-8") as fh:
                            data = json.load(fh)
                        if keep == "worldgen/biome":
                            data = {k: v for k, v in data.items() if k in BIOME_KEYS}
                            eff = data.get("effects", {})
                            data["effects"] = {k: v for k, v in eff.items() if k.endswith("color")}
                        rel = os.path.relpath(p, src).replace(os.sep, "/")
                        z.writestr(rel, json.dumps(data, separators=(",", ":")))
                        n += 1
    print(f"wrote {n} files to {out}")

if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
