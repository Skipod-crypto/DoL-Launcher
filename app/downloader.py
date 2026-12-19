"""下载器：多镜像回退 + 进度回调。"""
from __future__ import annotations

import os
import re
import shutil
import time
import urllib.request
from pathlib import Path
from typing import Callable

UA = {"User-Agent": "DoL-Launcher/1.0"}

# 键 = 任务 id，值 = 进度状态；给 UI 轮询用
TASKS: dict[str, dict] = {}


def _mirror_url(url: str, mirror: str) -> str:
    if not mirror:
        return url
    return mirror.rstrip("/") + "/" + url


def download(
    url: str,
    dest: Path,
    mirrors: list[str] | None = None,
    task_id: str = "",
    on_progress: Callable[[dict], None] | None = None,
    timeout: int = 30,
) -> Path:
    """下载 url 到 dest，按 mirrors 顺序尝试。失败抛最后一个异常。"""
    if not task_id:
        task_id = re.sub(r"[^0-9a-zA-Z]+", "-", url)[-40:]
    state = TASKS.setdefault(task_id, {})
    state.update({"status": "starting", "dest": str(dest), "url": url, "done": 0, "total": 0})

    dest.parent.mkdir(parents=True, exist_ok=True)
    mirrors = mirrors or [""]
    last_err: Exception | None = None

    for mirror in mirrors:
        full = _mirror_url(url, mirror)
        tmp = dest.with_suffix(dest.suffix + ".part")
        try:
            state.update({"status": "connecting", "mirror": mirror or "github", "done": 0})
            req = urllib.request.Request(full, headers=UA)
            with urllib.request.urlopen(req, timeout=timeout) as resp:
                total = int(resp.headers.get("Content-Length") or 0)
                state["total"] = total
                state["status"] = "downloading"
                done = 0
                start = time.time()
                with open(tmp, "wb") as f:
                    while True:
                        chunk = resp.read(1 << 18)
                        if not chunk:
                            break
                        f.write(chunk)
                        done += len(chunk)
                        elapsed = max(time.time() - start, 0.001)
                        state.update(
                            {
                                "done": done,
                                "total": total,
                                "speed": done / elapsed,
                                "percent": (done / total * 100) if total else 0,
                            }
                        )
                        if on_progress:
                            on_progress(state)
            if total and done != total:
                raise IOError(f"下载不完整 {done}/{total}")
            os.replace(tmp, dest)
            state.update({"status": "done", "percent": 100, "done": done})
            return dest
        except Exception as exc:  # noqa: BLE001 - 逐个镜像回退
            last_err = exc
            try:
                if tmp.exists():
                    tmp.unlink()
            except OSError:
                pass
            continue

    state.update({"status": "failed", "error": str(last_err)})
    raise RuntimeError(f"下载失败：{last_err}")


def fetch_json(url: str, mirrors: list[str] | None = None, timeout: int = 25):
    """抓 JSON，失败时逐镜像重试。"""
    import json

    last: Exception | None = None
    for mirror in mirrors or [""]:
        try:
            req = urllib.request.Request(_mirror_url(url, mirror), headers=UA)
            with urllib.request.urlopen(req, timeout=timeout) as r:
                return json.loads(r.read().decode("utf-8"))
        except Exception as exc:  # noqa: BLE001
            last = exc
    raise RuntimeError(str(last))


def disk_free(path: Path) -> int:
    try:
        return shutil.disk_usage(path).free
    except OSError:
        return 0
