"""Place les icônes du disque en vue par icônes, sans piloter le Finder."""
import sys
from pathlib import Path

from ds_store import DSStore


def write_layout(folder):
    positions = {
        "Tobin IA Video Studio.app": (166, 112),
        "Applications": (494, 112),
        "Installation.html": (330, 290),
    }
    for name in positions:
        if not (folder / name).exists() and not (folder / name).is_symlink():
            raise SystemExit(f"Élément manquant dans le disque de distribution : {name}")
    with DSStore.open(str(folder / ".DS_Store"), "w+") as store:
        store["."]["vSrn"] = ("long", 1)
        store["."]["vstl"] = ("type", b"icnv")
        store["."]["bwsp"] = {
            "ShowStatusBar": False,
            "ShowPathbar": False,
            "ShowToolbar": False,
            "ShowSidebar": False,
            "ShowTabView": False,
            "ContainerShowSidebar": False,
            "WindowBounds": "{{160, 140}, {660, 410}}",
        }
        store["."]["icvp"] = {
            "viewOptionsVersion": 1,
            "backgroundType": 0,
            "gridOffsetX": 0.0,
            "gridOffsetY": 0.0,
            "gridSpacing": 100.0,
            "arrangeBy": "none",
            "showIconPreview": False,
            "showItemInfo": False,
            "labelOnBottom": True,
            "textSize": 14.0,
            "iconSize": 96.0,
            "scrollPositionX": 0.0,
            "scrollPositionY": 0.0,
        }
        for name, position in positions.items():
            store[name]["Iloc"] = position


if __name__ == "__main__":
    write_layout(Path(sys.argv[1]))
