"""版本目录：从 GitHub 拉取可安装的游戏版本清单。

数据源（都在 GitHub Releases，国内可经镜像访问）：
- DoL-Lyra/Lyra                         整合包（本体+汉化+美化组合，开箱即用）
- Eltirosto/Degrees-of-Lewdity-Chinese-Localization   汉化组原版（ModLoader 骨架 + 汉化 mod）
- Lyoko-Jeremie/DoLModLoaderBuild        纯 ModLoader 版（不含汉化）
"""
from __future__ import annotations

import json
import re
import urllib.request
from typing import Any

UA = {"User-Agent": "DoL-Launcher/1.0"}
API = "https://api.github.com"

SOURCES: dict[str, dict[str, str]] = {
    "lyra": {
        "repo": "DoL-Lyra/Lyra",
        "label": "Lyra 整合包",
        "note": "本体 + 汉化 + 美化，解压即玩；美化组合已在包内",
    },
    "chs": {
        "repo": "Eltirosto/Degrees-of-Lewdity-Chinese-Localization",
        "label": "汉化组原版",
        "note": "汉化组官方构建，含 ModLoader 与汉化 mod，可自行再加模组/美化",
    },
    "vanilla": {
        "repo": "Lyoko-Jeremie/DoLModLoaderBuild",
        "label": "原版 + ModLoader",
        "note": "纯英文原版注入 ModLoader，适合自己配汉化与美化",
    },
}

# Lyra 资产名里的美化/功能标记 -> 中文可读说明
LYRA_TAGS = [
    ("goose-ucb", "Goose 特写 + 通用战斗美化"),
    ("goose", "Goose 特写"),
    ("besc-hikari-ucb", "BESC 身体 + Hikari 特写 + 战斗美化"),
    ("besc-hikari", "BESC 身体 + Hikari 特写"),
    ("besc-ucb", "BESC 身体 + 战斗美化"),
    ("besc", "BESC 身体美化"),
    ("au-f-ucb", "AU 女性特写 + 战斗美化"),
    ("au-f", "AU 女性特写"),
    ("au-m-ucb", "AU 男性特写 + 战斗美化"),
    ("au-m", "AU 男性特写"),
    ("au-a-ucb", "AU 中性特写 + 战斗美化"),
    ("au-a", "AU 中性特写"),
    ("hikari", "Hikari 特写"),
    ("ucb", "通用战斗美化"),
    ("polyfill", "兼容版（老浏览器内核）"),
]


def _get(url: str, timeout: int = 25) -> Any:
    req = urllib.request.Request(url, headers=UA)
    with urllib.request.urlopen(req, timeout=timeout) as r:
        return json.loads(r.read().decode("utf-8"))


def list_releases(key: str, limit: int = 6) -> list[dict[str, Any]]:
    """返回某个来源的发行版列表（不含资产）。"""
    meta = SOURCES.get(key)
    if not meta:
        raise KeyError(f"未知来源 {key}")
    data = _get(f"{API}/repos/{meta['repo']}/releases?per_page={limit}")
    out = []
    for rel in data:
        out.append(
            {
                "source": key,
                "tag": rel.get("tag_name", ""),
                "name": rel.get("name") or rel.get("tag_name", ""),
                "published": rel.get("published_at", ""),
                "prerelease": bool(rel.get("prerelease")),
                "assets": [
                    {
                        "name": a.get("name", ""),
                        "size": a.get("size", 0),
                        "url": a.get("browser_download_url", ""),
                        "digest": a.get("digest") or "",
                    }
                    for a in rel.get("assets", [])
                ],
            }
        )
    return out


def parse_version(text: str) -> tuple:
    """从 tag/文件名里抽出游戏版本号，如 0.5.12.13。"""
    m = re.search(r"(\d+\.\d+\.\d+(?:\.\d+)?)", text)
    return tuple(int(x) for x in m.group(1).split(".")) if m else ()


def describe_lyra_asset(name: str) -> dict[str, str]:
    """解析 Lyra 资产名 -> {variant, label, is_apk}。

    形如 DoL-0.5.12.13-Lyra-1.0.1a-goose-ucb-1207.zip
    """
    low = name.lower()
    is_apk = low.endswith(".apk")
    stem = re.sub(r"\.(zip|apk)$", "", low)
    m = re.search(r"lyra-[0-9.]+a-(.+?)-\d{3,4}(\.[\d]+)?$", stem)
    variant = m.group(1) if m else "base"
    label = next((cn for tag, cn in LYRA_TAGS if variant == tag), None)
    if label is None:
        for tag, cn in LYRA_TAGS:
            if tag in variant:
                label = cn
                break
    if not label:
        label = "基础版（仅本体+汉化+作弊+CSD）" if variant == "base" else variant
    return {"variant": variant, "label": label, "is_apk": is_apk}


def classify_assets(key: str, assets: list[dict[str, Any]]) -> list[dict[str, Any]]:
    """把资产分成可安装项（.zip）并附上说明，过滤 APK 与图片包。"""
    out = []
    for a in assets:
        name = a["name"]
        low = name.lower()
        if low.endswith(".apk"):
            continue
        if "imagepack" in low or low.endswith('.mod.zip'):
            continue
        if not low.endswith(".zip"):
            continue
        item = dict(a)
        if key == "lyra":
            item.update(describe_lyra_asset(name))
            item["kind"] = "整合包"
        elif key == "chs":
            has_modloader = "modloader" in low
            item["kind"] = "汉化整合（含 ModLoader）" if has_modloader else "汉化 mod 包"
            item["variant"] = "polyfill" if "polyfill" in low else "std"
            item["label"] = "兼容版" if "polyfill" in low else "标准版"
            item["installable"] = has_modloader
        else:
            item["kind"] = "原版"
            item["variant"] = "std"
            item["label"] = "标准版"
        item.setdefault("installable", True)
        out.append(item)
    return out
