"""Copy the 84 optional appearance archives from a local Switch MHXX RomFS."""

import argparse
from pathlib import Path
from shutil import copy2

PATHS = (
    "nativeNX/arc/otomo/mod/048/b.arc",
    "nativeNX/arc/otomo/mod/048/h.arc",
    "nativeNX/arc/otomo/mod/048/w.arc",
    "nativeNX/arc/otomo/mod/103/b.arc",
    "nativeNX/arc/otomo/mod/103/h.arc",
    "nativeNX/arc/otomo/mod/103/w.arc",
    "nativeNX/arc/otomo/mod/167/b.arc",
    "nativeNX/arc/otomo/mod/167/h.arc",
    "nativeNX/arc/otomo/mod/167/w.arc",
    "nativeNX/arc/otomo/mod/215/b.arc",
    "nativeNX/arc/otomo/mod/215/h.arc",
    "nativeNX/arc/otomo/mod/215/w.arc",
    "nativeNX/arc/player/com/f/247/arm.arc",
    "nativeNX/arc/player/com/f/247/body.arc",
    "nativeNX/arc/player/com/f/247/helm.arc",
    "nativeNX/arc/player/com/f/247/leg.arc",
    "nativeNX/arc/player/com/f/247/wst.arc",
    "nativeNX/arc/player/com/f/313/arm.arc",
    "nativeNX/arc/player/com/f/313/body.arc",
    "nativeNX/arc/player/com/f/313/helm.arc",
    "nativeNX/arc/player/com/f/313/leg.arc",
    "nativeNX/arc/player/com/f/313/wst.arc",
    "nativeNX/arc/player/com/f/565/arm.arc",
    "nativeNX/arc/player/com/f/565/body.arc",
    "nativeNX/arc/player/com/f/565/helm.arc",
    "nativeNX/arc/player/com/f/565/leg.arc",
    "nativeNX/arc/player/com/f/565/wst.arc",
    "nativeNX/arc/player/com/f/690/arm.arc",
    "nativeNX/arc/player/com/f/690/body.arc",
    "nativeNX/arc/player/com/f/690/helm.arc",
    "nativeNX/arc/player/com/f/690/leg.arc",
    "nativeNX/arc/player/com/f/690/wst.arc",
    "nativeNX/arc/player/com/f/693/arm.arc",
    "nativeNX/arc/player/com/f/693/body.arc",
    "nativeNX/arc/player/com/f/693/helm.arc",
    "nativeNX/arc/player/com/f/693/leg.arc",
    "nativeNX/arc/player/com/f/743/arm.arc",
    "nativeNX/arc/player/com/f/743/body.arc",
    "nativeNX/arc/player/com/f/743/helm.arc",
    "nativeNX/arc/player/com/f/743/leg.arc",
    "nativeNX/arc/player/com/f/743/wst.arc",
    "nativeNX/arc/player/com/f/744/arm.arc",
    "nativeNX/arc/player/com/f/744/body.arc",
    "nativeNX/arc/player/com/f/744/helm.arc",
    "nativeNX/arc/player/com/f/744/leg.arc",
    "nativeNX/arc/player/com/m/247/arm.arc",
    "nativeNX/arc/player/com/m/247/body.arc",
    "nativeNX/arc/player/com/m/247/helm.arc",
    "nativeNX/arc/player/com/m/247/leg.arc",
    "nativeNX/arc/player/com/m/247/wst.arc",
    "nativeNX/arc/player/com/m/313/arm.arc",
    "nativeNX/arc/player/com/m/313/body.arc",
    "nativeNX/arc/player/com/m/313/helm.arc",
    "nativeNX/arc/player/com/m/313/leg.arc",
    "nativeNX/arc/player/com/m/313/wst.arc",
    "nativeNX/arc/player/com/m/565/arm.arc",
    "nativeNX/arc/player/com/m/565/body.arc",
    "nativeNX/arc/player/com/m/565/helm.arc",
    "nativeNX/arc/player/com/m/565/leg.arc",
    "nativeNX/arc/player/com/m/565/wst.arc",
    "nativeNX/arc/player/com/m/690/arm.arc",
    "nativeNX/arc/player/com/m/690/body.arc",
    "nativeNX/arc/player/com/m/690/helm.arc",
    "nativeNX/arc/player/com/m/690/leg.arc",
    "nativeNX/arc/player/com/m/690/wst.arc",
    "nativeNX/arc/player/com/m/693/arm.arc",
    "nativeNX/arc/player/com/m/693/body.arc",
    "nativeNX/arc/player/com/m/693/helm.arc",
    "nativeNX/arc/player/com/m/693/leg.arc",
    "nativeNX/arc/player/com/m/743/arm.arc",
    "nativeNX/arc/player/com/m/743/body.arc",
    "nativeNX/arc/player/com/m/743/helm.arc",
    "nativeNX/arc/player/com/m/743/leg.arc",
    "nativeNX/arc/player/com/m/743/wst.arc",
    "nativeNX/arc/player/com/m/744/arm.arc",
    "nativeNX/arc/player/com/m/744/body.arc",
    "nativeNX/arc/player/com/m/744/helm.arc",
    "nativeNX/arc/player/com/m/744/leg.arc",
    "nativeNX/arc/weapon/w01/131.arc",
    "nativeNX/arc/weapon/w07/075.arc",
    "nativeNX/arc/weapon/w07/186.arc",
    "nativeNX/arc/weapon/w11/163.arc",
    "nativeNX/arc/weapon/w12/143.arc",
    "nativeNX/arc/weapon/w14/015.arc",
)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mhxx_romfs", type=Path, help="Extracted romfs containing nativeNX")
    parser.add_argument("mod_directory", type=Path, nargs="?", default=Path(__file__).resolve().parent,
                        help="Installed MHGU_Free_Transmog folder")
    args = parser.parse_args()
    source = args.mhxx_romfs.resolve()
    target = (args.mod_directory / "romfs").resolve()
    if source == target:
        parser.error("Select the installed MOD folder as the destination.")
    if not (target / "nativeNX/plugins/free_transmog.nro").is_file():
        parser.error("The destination must contain the installed free_transmog.nro.")
    for relative in PATHS:
        path = source / relative
        if not path.is_file():
            parser.error(f"Missing MHXX archive: {relative}")
        with path.open("rb") as stream:
            if stream.read(6) != b"ARC\0\x11\0":
                parser.error(f"Unexpected archive format: {relative}")
        destination = target / relative
        if destination.exists() and destination.read_bytes() != path.read_bytes():
            parser.error(f"Conflicting file in the MOD directory: {relative}")
    for relative in PATHS:
        destination = target / relative
        if not destination.exists():
            destination.parent.mkdir(parents=True, exist_ok=True)
            copy2(source / relative, destination)
    print(f"Ready: {len(PATHS)} MHXX model archives in {target}")


if __name__ == "__main__":
    main()
