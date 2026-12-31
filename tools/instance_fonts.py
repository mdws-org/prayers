import sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer
src, dst = sys.argv[1], sys.argv[2]
for path, stem in [(f"{src}/ebgaramond-var.woff2", "EBGaramond"), (f"{src}/ebgaramond-italic-var.woff2", "EBGaramond-Italic")]:
    base = TTFont(path)
    print(stem, "axes:", [(a.axisTag, a.minValue, a.maxValue) for a in base["fvar"].axes])
    for w in (400, 500):
        f = TTFont(path)
        inst = instancer.instantiateVariableFont(f, {"wght": w}, updateFontNames=True)
        inst.flavor = None
        out = f"{dst}/{stem}-{w}.ttf"
        inst.save(out)
        feats = sorted({fr.FeatureTag for fr in inst["GSUB"].table.FeatureList.FeatureRecord})
        print(out, "GSUB:", " ".join(feats))
# Typographic family/subfamily so every weight groups under "EB Garamond".
import glob
for out in glob.glob(f"{dst}/*.ttf"):
    f = TTFont(out)
    italic = "Italic" in out
    medium = out.endswith("-500.ttf")
    sub = ("Medium " if medium else "") + ("Italic" if italic else ("Regular" if not medium else ""))
    sub = sub.strip()
    name = f["name"]
    for pid, eid, lid in ((3, 1, 0x409), (1, 0, 0)):
        name.setName("EB Garamond", 16, pid, eid, lid)
        name.setName(sub, 17, pid, eid, lid)
    f.save(out)
    print(out, "->", name.getDebugName(16), "/", name.getDebugName(17), f["OS/2"].usWeightClass)
