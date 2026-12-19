"""版本管理：安装、扫描、启动、删除。

核心是「一个版本一个端口，端口即 origin」——浏览器会把不同端口视为不同站点，
于是每个版本的 IndexedDB 存档、模组旁加载、设置天然隔离。
"""
from __future__ import annotations

import mmap
import re
import shutil
import subprocess
import time
import uuid
from pathlib import Path
from typing import Any

from . import config, util

GAME_FILE = "Degrees of Lewdity.html"
MODS_DIR = "mods"


def _slug(text: str) -> str:
    s = re.sub(r"[^0-9a-zA-Z.]+", "-", text).strip("-").lower()
    return s or "version"


def read_game_info(root: Path) -> dict[str, Any]:
    """只读映射 HTML，优先读取 StartConfig，避免把依赖库版本当成游戏版本。"""
    info: dict[str, Any] = {"title": "", "game_version": "", "mods_embedded": 0, "has_modloader": False}
    html = root / GAME_FILE
    if not html.is_file() or not html.stat().st_size:
        return info
    with html.open('rb') as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        m = re.search(rb'<title>(.*?)</title>', data[:200000], re.S | re.I)
        if m:
            info['title'] = m[1].decode('utf-8', 'replace').strip()
        match = re.search(rb'StartConfig\s*=\s*\{[^}]{0,1500}?\bversion\s*:\s*["\']([0-9.]+)', data)
        fallback = re.search(r'\b(0\.\d+\.\d+\.\d+)', root.name)
        info['game_version'] = match[1].decode() if match else fallback[1] if fallback else ''
        info['has_modloader'] = data.find(b'modDataValueZipList') >= 0 or data.find(b'modList.json') >= 0
        info['html_size'] = len(data)
    return info


def detect_port(root: Path) -> int:
    return config.next_port()


def register(root: Path, name: str, source: str = "", tag: str = "", variant: str = "", port: int | None = None) -> dict:
    """把一个已解压好的版本目录登记到配置里。"""
    root = root.resolve()
    info = read_game_info(root)
    if not info.get('html_size') or (root / GAME_FILE).resolve().parent != root:
        raise ValueError(f'目录中没有有效的 {GAME_FILE}')
    versions = config.get_versions()
    cfg = config.load()
    archived = next((v for v in cfg['archived'] if Path(v['path']).resolve() == root), None)
    if archived:
        cfg['archived'].remove(archived)
        archived.update(game_version=info['game_version'], has_modloader=info['has_modloader'])
        cfg['versions'].append(archived)
        cfg['last_opened'] = archived['id']
        config.save(cfg)
        return archived
    existing = next((v for v in versions if Path(v["path"]).resolve() == root), None)
    now = time.strftime("%Y-%m-%d %H:%M:%S")
    if existing:
        existing.update(
            {
                "name": name or existing.get("name"),
                "source": source or existing.get("source", ""),
                "tag": tag or existing.get("tag", ""),
                "variant": variant or existing.get("variant", ""),
                "game_version": info["game_version"] or existing.get("game_version", ""),
            }
        )
        config.set_versions(versions)
        return existing

    if port is not None and (not 1024 <= port <= 65535 or any(v['port'] == port for v in versions + cfg['archived'])):
        raise ValueError('端口无效或已被其他版本保留')
    vid = f"{_slug(tag or info['game_version'] or name)[:55]}-{uuid.uuid4().hex[:12]}"
    entry = {
        "id": vid,
        "name": name,
        "path": str(root),
        "port": port or detect_port(root),
        "source": source,
        "tag": tag,
        "variant": variant,
        "game_version": info["game_version"],
        "has_modloader": info['has_modloader'],
        "installed_at": now,
        "last_played": "",
        "notes": "",
    }
    versions.append(entry)
    config.set_versions(versions)
    config.update(last_opened=vid)
    return entry


def install_from_zip(zip_path: Path, name: str, source: str, tag: str, variant: str = "", on_step=None) -> dict:
    """解压 zip 到 data/versions/<slug>，登记并返回。"""
    target = config.VERSIONS_DIR / (_slug(tag or zip_path.stem)[:48] + '-' + uuid.uuid4().hex[:12])
    target.mkdir(parents=True, exist_ok=False)
    if on_step:
        on_step("extracting", f"解包到 {target.name}")
    try:
        util.safe_extract(zip_path, target)
        util.flatten_wrapper(target, GAME_FILE)
        if not (target / GAME_FILE).is_file():
            raise ValueError(f"{zip_path.name} 里没有找到 {GAME_FILE}")
    except Exception:
        if target.resolve().parent == config.VERSIONS_DIR.resolve():
            shutil.rmtree(target, ignore_errors=True)
        raise
    if on_step:
        on_step("registering", "登记版本")
    with config._lock:
        return register(target, name, source, tag, variant)


def list_versions(include_missing: bool = False) -> list[dict[str, Any]]:
    out = []
    for v in config.get_versions():
        root = Path(v["path"])
        item = dict(v)
        item["exists"] = (root / GAME_FILE).exists()
        if not item["exists"] and not include_missing:
            item["status"] = "missing"
        item["mods_count"] = count_mods(root) if item["exists"] else 0
        out.append(item)
    out.sort(key=lambda v: (v.get("last_played") or v.get("installed_at") or ""), reverse=True)
    return out


def count_mods(root: Path) -> int:
    d = root / MODS_DIR
    if not d.is_dir():
        return 0
    return len([p for p in d.iterdir() if p.suffix.lower() == ".zip"])


def forget_version(vid: str) -> None:
    """保留 origin；同目录重新登记可以找回原存档。"""
    cfg = config.load()
    cfg['archived'].extend(v for v in cfg['versions'] if v['id'] == vid)
    cfg['versions'] = [v for v in cfg['versions'] if v['id'] != vid]
    if cfg['last_opened'] == vid:
        cfg['last_opened'] = ''
    config.save(cfg)


# --------------------------------------------------------------------------
# 启动
# --------------------------------------------------------------------------

PROCS: dict[str, subprocess.Popen] = {}


def edge_exe() -> str:
    cfg = config.load()
    custom = (cfg.get("browser") or {}).get("exe") or ""
    if custom and Path(custom).exists():
        return custom
    for cand in (
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    ):
        if Path(cand).exists():
            return cand
    return ""


def launch(vid: str, port: int, extra_args: list[str] | None = None) -> dict:
    """用独立窗口打开 http://127.0.0.1:<port>/ ，返回进程信息。"""
    cfg = config.load()
    bcfg = cfg.get("browser") or {}
    exe = edge_exe()
    if not exe:
        raise RuntimeError("没找到 Edge/Chrome，请在设置里指定浏览器路径")

    profile = Path(bcfg.get("profile") or config.PROFILE_DIR)
    profile.mkdir(parents=True, exist_ok=True)
    url = f"http://127.0.0.1:{port}/"
    size = str(bcfg.get("window_size") or "1440,900")

    args = [
        exe,
        f"--app={url}",
        f"--user-data-dir={profile}",
        f"--window-size={size}",
        "--no-first-run",
        "--no-default-browser-check",
        "--disable-features=Translate",
    ]
    if extra_args:
        args.extend(extra_args)
    proc = subprocess.Popen(args, close_fds=True)
    PROCS[vid] = proc
    if not vid:
        return {'pid': proc.pid, 'url': url}

    versions = config.get_versions()
    for v in versions:
        if v["id"] == vid:
            v["last_played"] = time.strftime("%Y-%m-%d %H:%M:%S")
    config.set_versions(versions)
    config.update(last_opened=vid)
    return {"pid": proc.pid, "url": url, "exe": exe, "profile": str(profile)}


def open_browser_tab(port: int) -> None:
    """默认浏览器打开（非独立窗口），用于对比排查。"""
    import webbrowser

    webbrowser.open(f"http://127.0.0.1:{port}/")


# --------------------------------------------------------------------------
# 扫描外部安装
# --------------------------------------------------------------------------

def scan_dirs(roots: list[str], depth: int = 3) -> list[dict[str, Any]]:
    """在给定根目录下找 Degrees of Lewdity.html，返回候选安装。"""
    found: list[dict[str, Any]] = []
    known = {Path(v["path"]).resolve() for v in config.get_versions()}
    for root in roots:
        base = Path(root)
        if not base.exists():
            continue
        for html in _walk_html(base, depth):
            folder = html.parent
            if folder.resolve() in known:
                continue
            info = read_game_info(folder)
            found.append(
                {
                    "path": str(folder),
                    "name": folder.name,
                    "game_version": info.get("game_version", ""),
                    "mods_count": count_mods(folder),
                    "has_modloader": info.get("has_modloader", False),
                }
            )
    return found


def _walk_html(base: Path, depth: int):
    base = base.resolve()
    stack = [(base, 0)]
    while stack:
        cur, level = stack.pop()
        try:
            entries = list(cur.iterdir())
        except (PermissionError, OSError):
            continue
        for p in entries:
            try:
                if p.is_file() and p.name.lower() == GAME_FILE.lower():
                    yield p
                elif level < depth and not p.name.startswith('.') and p.is_dir() and not p.is_symlink() and not p.is_junction():
                    stack.append((p, level + 1))
            except OSError:
                continue
