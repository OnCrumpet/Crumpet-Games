#!/usr/bin/env python3
"""Finish the APK cargo-apk built: the banner a TV's home screen shows, and no backup.

cargo-apk (0.10) writes the manifest from crates/app/Cargo.toml, but knows no TV banner,
and without one a TV shows an empty tile; nor can it say that the app's files stay out of
Android's backups. This takes the manifest cargo-apk wrote, adds both, packages it again with the same resources and keeps the native libraries as
they were. Then it aligns the package and signs it with the key given, or leaves it
unsigned for a release, which is signed afterwards. (Crumpet Market's script of the same
name does this too, and more that is only Market's.)

    python3 scripts/android-finish.py target/debug/apk          # signed with the debug key
    python3 scripts/android-finish.py target/release/apk --unsigned --out aligned.apk

Needs ANDROID_HOME, with platforms;android-34 and build-tools 35.0.0 (or those BUILD_TOOLS
names).
"""

import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
import zipfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
RES = os.path.join(ROOT, "packaging", "android", "res")
NS = "http://schemas.android.com/apk/res/android"
A = "{%s}" % NS


def patched(manifest: str) -> bytes:
    """The manifest with the banner on the app and on its activity, and without backups. Finishing a package
    twice changes nothing more."""
    ET.register_namespace("android", NS)
    root = ET.parse(manifest).getroot()
    application = root.find("application")
    if application is None:
        sys.exit(f"{manifest} has no <application>")
    for shown in [application, *application.findall("activity")]:
        shown.set(A + "banner", "@drawable/banner")
    # Android copies an app's files to the person's Google account, and to a new phone,
    # unless told not to. These hold their sign-in, which is to stay on this device. (The
    # first two are for the account and for older Androids; from Android 12 on, some phones
    # move files to a new one all the same, and go by the third.)
    application.set(A + "allowBackup", "false")
    application.set(A + "fullBackupContent", "false")
    application.set(A + "dataExtractionRules", "@xml/data_extraction_rules")
    return ET.tostring(root, encoding="utf-8", xml_declaration=True)


def tool(sdk: str, name: str) -> str:
    path = os.path.join(sdk, "build-tools", os.environ.get("BUILD_TOOLS", "35.0.0"), name)
    if not os.path.exists(path):
        sys.exit(f"No {name} at {path}: install build-tools with sdkmanager.")
    return path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("apk_dir", help="cargo-apk's output folder (holds AndroidManifest.xml and the .apk)")
    parser.add_argument("--apk", default="crumpet-games.apk", help="the package's file name in that folder")
    parser.add_argument("--out", help="where to write the finished package (default: over the one built)")
    parser.add_argument("--unsigned", action="store_true", help="align only; it is signed afterwards")
    parser.add_argument("--keystore", default=os.path.expanduser("~/.android/debug.keystore"))
    parser.add_argument("--ks-pass", default="pass:android", help="as apksigner takes it (pass:..., env:...)")
    args = parser.parse_args()

    sdk = os.environ.get("ANDROID_HOME") or sys.exit("Set ANDROID_HOME to the Android SDK.")
    built = os.path.join(args.apk_dir, args.apk)
    manifest = os.path.join(args.apk_dir, "AndroidManifest.xml")
    for needed in (built, manifest):
        if not os.path.exists(needed):
            sys.exit(f"Missing {needed}")

    with tempfile.TemporaryDirectory(dir=args.apk_dir) as work:
        text = os.path.join(work, "AndroidManifest.xml")
        with open(text, "wb") as file:
            file.write(patched(manifest))
        jar = os.path.join(sdk, "platforms", "android-34", "android.jar")
        packaged = os.path.join(work, "packaged.apk")
        # The same call cargo-apk makes, with the finished manifest.
        subprocess.run(
            [tool(sdk, "aapt"), "package", "-f", "-F", packaged, "-M", text, "-S", RES, "-I", jar],
            check=True,
        )
        # Everything else (the native libraries) comes across as it was stored: one kept
        # uncompressed must stay so, for Android to load it from the package.
        with zipfile.ZipFile(built) as old, zipfile.ZipFile(packaged, "a") as new:
            have = set(new.namelist())
            for item in old.infolist():
                if item.filename not in have and not item.filename.startswith(("res/", "META-INF/")):
                    new.writestr(item, old.read(item.filename), compress_type=item.compress_type)
        aligned = os.path.join(work, "aligned.apk")
        subprocess.run([tool(sdk, "zipalign"), "-f", "-p", "4", packaged, aligned], check=True)
        if not args.unsigned:
            subprocess.run(
                [tool(sdk, "apksigner"), "sign", "--ks", args.keystore, "--ks-pass", args.ks_pass, aligned],
                check=True,
            )
        out = os.path.abspath(args.out or built)
        shutil.copyfile(aligned, out)
    print(f"Finished {out}")


if __name__ == "__main__":
    main()
