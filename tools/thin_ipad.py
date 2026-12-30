"""Remove iPhone-only renditions from Bern's ad hoc iPad release archive."""

import json
import plistlib
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path


def run(*args):
    subprocess.run(args, check=True)


def renditions(catalog: Path):
    rows = json.loads(subprocess.check_output(["xcrun", "assetutil", "--info", catalog]))
    # The catalog header has a build timestamp. Compare the actual renditions.
    return sorted(
        json.dumps(r, sort_keys=True)
        for r in rows
        if "AssetType" in r and r.get("Idiom") != "phone"
    )


def thin(ipa: Path):
    with tempfile.TemporaryDirectory(dir=ipa.parent) as tmp:
        root = Path(tmp)
        payload = root / "Payload"
        run("ditto", "-x", "-k", ipa, root)
        (app,) = payload.glob("*.app")
        info = plistlib.loads((app / "Info.plist").read_bytes())
        signature = subprocess.check_output(
            ["codesign", "-dv", app], stderr=subprocess.STDOUT
        )
        # Do not narrow supported devices or replace a distribution signature.
        if info.get("UIDeviceFamily") != [2] or b"Signature=adhoc" not in signature:
            print("保留原始设备支持范围和签名")
            return

        catalog = app / "Assets.car"
        filtered = root / "ipad.car"
        run("xcrun", "assetutil", "--idiom", "pad", "--output", filtered, catalog)
        run("xcrun", "assetutil", "--validate-file", filtered)
        if filtered.stat().st_size < catalog.stat().st_size:
            if renditions(catalog) != renditions(filtered):
                raise RuntimeError("iPad 或通用资源发生了变化，保留原包")
            filtered.replace(catalog)
            run("codesign", "--force", "--sign", "-", "--preserve-metadata=entitlements", app)
        run("codesign", "--verify", "--strict", app)
        result = root / "ipad.ipa"
        # Keep the IPA a regular Deflate ZIP on both local and CI machines.
        if seven_zip := shutil.which("7zz") or shutil.which("7z"):
            subprocess.run(
                [seven_zip, "a", "-tzip", "-mm=Deflate", "-mx=9", "-mmt=2", result, "Payload"],
                check=True,
                cwd=root,
            )
        else:
            print("未找到 7-Zip，使用系统压缩。可安装 sevenzip 后重新压缩这个包。")
            run("ditto", "-c", "-k", "--norsrc", "--keepParent", payload, result)
        checked = root / "checked"
        run("ditto", "-x", "-k", result, checked)
        run("codesign", "--verify", "--strict", checked / "Payload" / app.name)
        print(f"iPad 安装包 {ipa.stat().st_size:,} → {result.stat().st_size:,} 字节")
        if result.stat().st_size < ipa.stat().st_size:
            result.replace(ipa)


if __name__ == "__main__":
    thin(Path(sys.argv[1]).resolve())
