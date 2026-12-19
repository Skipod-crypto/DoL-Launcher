"""配置与路径管理。

所有可写数据都落在 data/ 下，和程序代码分离，方便备份与搬移。
"""
from __future__ import annotations

import json
import os
import threading
from pathlib import Path
from typing import Any

APP_DIR = Path(__file__).resolve().parent
ROOT_DIR = APP_DIR.parent
DATA_DIR = ROOT_DIR / "data"
VERSIONS_DIR = DATA_DIR / "versions"
BACKUPS_DIR = DATA_DIR / "backups"
PROFILE_DIR = DATA_DIR / "browser-profile"
CONFIG_PATH = DATA_DIR / "config.json"

DEFAULT_CONFIG: dict[str, Any] = {
    "port_start": 20001,
    "browser": {
        "exe": "",
        "profile": str(PROFILE_DIR),
        "window_size": "1440,900",
        "use_app_mode": True,
    },
    "download": {
        "mirrors": [""],
        "concurrency": 4,
    },
    "versions": [],
    "archived": [],
    "last_opened": "",
}

_lock = threading.RLock()


def ensure_dirs() -> None:
    for d in (DATA_DIR, VERSIONS_DIR, BACKUPS_DIR, PROFILE_DIR):
        d.mkdir(parents=True, exist_ok=True)


def _deep_merge(base: dict, patch: dict) -> dict:
    out = dict(base)
    for k, v in patch.items():
        if isinstance(v, dict) and isinstance(out.get(k), dict):
            out[k] = _deep_merge(out[k], v)
        else:
            out[k] = v
    return out


def load() -> dict[str, Any]:
    ensure_dirs()
    with _lock:
        if not CONFIG_PATH.exists():
            save(DEFAULT_CONFIG)
            return json.loads(json.dumps(DEFAULT_CONFIG))
        try:
            raw = json.loads(CONFIG_PATH.read_text(encoding="utf-8"))
        except (json.JSONDecodeError, OSError) as exc:
            raise RuntimeError(f"配置无法读取，已停止以保护存档映射：{CONFIG_PATH}") from exc
        if not isinstance(raw, dict) or not isinstance(raw.get('versions'), list):
            raise ValueError('配置格式异常，请检查 config.json')
        return _deep_merge(DEFAULT_CONFIG, raw)


def save(cfg: dict[str, Any]) -> None:
    ensure_dirs()
    with _lock:
        tmp = CONFIG_PATH.with_suffix(".json.tmp")
        tmp.write_text(json.dumps(cfg, ensure_ascii=False, indent=2), encoding="utf-8")
        os.replace(tmp, CONFIG_PATH)


def update(**patch: Any) -> dict[str, Any]:
    with _lock:
        cfg = load()
        cfg = _deep_merge(cfg, patch)
        save(cfg)
        return cfg


def get_versions() -> list[dict[str, Any]]:
    return list(load().get("versions", []))


def set_versions(items: list[dict[str, Any]]) -> None:
    with _lock:
        cfg = load()
        cfg["versions"] = items
        save(cfg)


def find_version(vid: str) -> dict[str, Any] | None:
    for v in get_versions():
        if v.get("id") == vid:
            return v
    return None


def next_port() -> int:
    cfg = load()
    used = {int(v['port']) for v in cfg['versions'] + cfg['archived']}
    port = int(cfg.get("port_start", 20001))
    while port in used:
        port += 1
    if port > 65535:
        raise ValueError('无可用端口')
    return port
