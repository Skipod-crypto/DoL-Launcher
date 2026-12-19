"""通用工具：zip 解包、LZString、杂项。"""
from __future__ import annotations

import hashlib
import json
import os
import shutil
import struct
import re
import zipfile
from pathlib import Path
from typing import Any, Callable

# --------------------------------------------------------------------------
# 压缩包
# --------------------------------------------------------------------------

_SKIP_NAMES = {"__MACOSX", ".DS_Store", "Thumbs.db"}


def _is_junk(name: str) -> bool:
    parts = name.replace("\\", "/").split("/")
    return any(p in _SKIP_NAMES for p in parts)


def safe_extract(zip_path: Path, dest: Path, progress: Callable[[int, int], None] | None = None) -> int:
    """解压到 dest，防止 zip 路径穿越。返回解出的文件数。"""
    dest.mkdir(parents=True, exist_ok=True)
    root = dest.resolve()
    count = 0
    with zipfile.ZipFile(zip_path) as zf:
        members = [m for m in zf.infolist() if not _is_junk(m.filename)]
        total = len(members)
        budget = min(6 << 30, shutil.disk_usage(root).free - (128 << 20))
        if total > 150000 or sum(m.file_size for m in members) > budget:
            raise ValueError('文件数过多、展开超过 6 GiB 或磁盘空间不足')
        for i, member in enumerate(members, 1):
            parts = member.filename.replace('\\', '/').rstrip('/').split('/')
            if any(not p or p in ('.', '..') or ':' in p or os.path.isreserved(p) for p in parts):
                raise ValueError('压缩包包含不安全路径')
            target = (dest / member.filename).resolve()
            if root != target and root not in target.parents:
                raise ValueError('路径越界')
            if member.is_dir():
                target.mkdir(parents=True, exist_ok=True)
                continue
            target.parent.mkdir(parents=True, exist_ok=True)
            with zf.open(member) as src, open(target, "xb") as out:
                while True:
                    chunk = src.read(1 << 20)
                    if not chunk:
                        break
                    out.write(chunk)
            count += 1
            if progress:
                progress(i, total)
    return count


def flatten_wrapper(folder: Path, game_file: str = "Degrees of Lewdity.html") -> Path:
    """有些包解压后多一层目录，把唯一子目录的内容上提一层。返回实际根目录。"""
    if (folder / game_file).exists():
        return folder
    entries = [p for p in folder.iterdir() if not _is_junk(p.name)]
    if len(entries) == 1 and entries[0].is_dir():
        inner = entries[0]
        if (inner / game_file).exists():
            for item in inner.iterdir():
                target = folder / item.name
                if target.exists():
                    continue
                item.rename(target)
            try:
                inner.rmdir()
            except OSError:
                pass
    return folder


def read_boot(zip_path: Path) -> dict[str, Any] | None:
    """从 mod zip 里读 boot.json（单层目录内也算）。"""
    try:
        with zipfile.ZipFile(zip_path) as zf:
            names = zf.namelist()
            cands = [n for n in names if n.lower().endswith("boot.json") and n.count("/") <= 1]
            cands.sort(key=len)
            for name in cands:
                if zf.getinfo(name).file_size > 4 << 20:
                    continue
                raw = zf.read(name).decode("utf-8-sig", "replace")
                data = parse_json5(raw)
                if isinstance(data, dict) and data.get("name"):
                    return data
    except (zipfile.BadZipFile, OSError, UnicodeDecodeError):
        return None
    return None


def parse_json5(text: str) -> Any:
    """容忍注释与尾逗号的 JSON 解析（boot.json 常见写法）。"""
    try:
        return json.loads(text)
    except json.JSONDecodeError:
        pass
    cleaned = re.sub(r"/\*.*?\*/", "", text, flags=re.S)
    cleaned = re.sub(r'(^|\s)//[^\n]*', r"\1", cleaned)
    cleaned = re.sub(r",(\s*[}\]])", r"\1", cleaned)
    try:
        return json.loads(cleaned)
    except json.JSONDecodeError:
        return None


def sha256_of(path: Path, limit: int = 0) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        remaining = limit
        while True:
            size = 1 << 20 if not limit else min(1 << 20, remaining)
            if limit and remaining <= 0:
                break
            chunk = f.read(size)
            if not chunk:
                break
            h.update(chunk)
            if limit:
                remaining -= len(chunk)
    return h.hexdigest()


def human_size(num: float) -> str:
    for unit in ("B", "KB", "MB", "GB", "TB"):
        if num < 1024 or unit == "TB":
            return f"{num:.0f} {unit}" if unit == "B" else f"{num:.1f} {unit}"
        num /= 1024
    return f"{num:.1f} TB"


def dir_size(path: Path) -> int:
    total = 0
    for p in path.rglob("*"):
        if p.is_file():
            try:
                total += p.stat().st_size
            except OSError:
                pass
    return total


# --------------------------------------------------------------------------
# LZString —— DoL 的 .save 文件就是 LZString.compressToBase64(JSON)
# 对齐游戏内 lz-string 1.3.3 的 UTF-16 码元与 Base64 包装。
# --------------------------------------------------------------------------

_KEY_B64 = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/="
_B64_REV: dict[str, int] = {c: i for i, c in enumerate(_KEY_B64)}


def decompress_from_base64(data: str) -> str:
    if data is None or data == "":
        return ""
    data = ''.join(data.split())
    # 游戏可能在首段之后拼接另一段压缩元数据；解码只读到首个结束码，备份保留原件。
    if not re.fullmatch(r'[A-Za-z0-9+/=]+', data):
        raise ValueError('无效的 Base64 存档')
    try:
        raw = _decompress(len(data), 32, lambda i: _B64_REV[data[i]] if i < len(data) else 0)
        return raw.encode('utf-16-le', 'surrogatepass').decode('utf-16-le', 'surrogatepass')
    except IndexError as exc:
        raise ValueError('存档已截断') from exc


def _decompress(length: int, reset_value: int, get_next_value: Callable[[int], int]) -> str:
    dictionary: dict[int, str] = {0: "\x00", 1: "\x01", 2: "\x02"}
    enlarge_in = 4
    dict_size = 4
    num_bits = 3
    result: list[str] = []

    state = {"val": get_next_value(0), "position": reset_value, "index": 1}

    def read_bits(count: int) -> int:
        bits = 0
        power = 1
        maxpower = 1 << count
        while power != maxpower:
            resb = state["val"] & state["position"]
            state["position"] >>= 1
            if state["position"] == 0:
                state["position"] = reset_value
                state["val"] = get_next_value(state["index"])
                state["index"] += 1
            if resb > 0:
                bits |= power
            power <<= 1
        return bits

    nxt = read_bits(2)
    if nxt == 0:
        c = chr(read_bits(8))
    elif nxt == 1:
        c = chr(read_bits(16))
    elif nxt == 2:
        return ""
    else:
        raise ValueError("坏的 LZString 数据")

    dictionary[3] = c
    w = c
    result.append(c)

    output_len = 1
    while True:
        if state["index"] > length:
            raise ValueError('存档已截断')
        code = read_bits(num_bits)

        if code == 0:
            dictionary[dict_size] = chr(read_bits(8))
            dict_size += 1
            code = dict_size - 1
            enlarge_in -= 1
        elif code == 1:
            dictionary[dict_size] = chr(read_bits(16))
            dict_size += 1
            code = dict_size - 1
            enlarge_in -= 1
        elif code == 2:
            return "".join(result)

        if enlarge_in == 0:
            enlarge_in = 1 << num_bits
            num_bits += 1

        if code in dictionary:
            entry = dictionary[code]
        elif code == dict_size:
            entry = w + w[0]
        else:
            raise ValueError('损坏的压缩数据')

        output_len += len(entry)
        if output_len > (16 << 20) or dict_size > 1000000:
            raise ValueError('存档解压超过安全上限')
        result.append(entry)
        dictionary[dict_size] = w + entry[0]
        dict_size += 1
        enlarge_in -= 1
        w = entry

        if enlarge_in == 0:
            enlarge_in = 1 << num_bits
            num_bits += 1


def compress_to_base64(text: str) -> str:
    if text is None:
        return ""
    units = struct.iter_unpack('<H', text.encode('utf-16-le', 'surrogatepass'))
    res = _compress_utf16(''.join(chr(n) for n, in units))
    res = encode_utf16_to_base64(res)
    rem = len(res) % 4
    if rem == 0:
        return res
    return res + "=" * (4 - rem)
    

def _compress_utf16(uncompressed: str) -> str:
    bits_per_char = 15
    dictionary: dict[str, int] = {}
    to_create: dict[str, bool] = {}
    enlarge_in = 2
    dict_size = 3
    num_bits = 2
    data: list[str] = []
    st = {"val": 0, "pos": 0}

    def push_bit(bit: int) -> None:
        st["val"] = (st["val"] << 1) | (bit & 1)
        if st["pos"] == bits_per_char:
            data.append(chr(st["val"]))
            st["val"] = 0
            st["pos"] = 0
        else:
            st["pos"] += 1

    def write_low_first(value: int, count: int) -> None:
        for _ in range(count):
            push_bit(value & 1)
            value >>= 1

    def write_zeros(count: int) -> None:
        for _ in range(count):
            push_bit(0)

    def shrink() -> None:
        nonlocal enlarge_in, num_bits
        enlarge_in -= 1
        if enlarge_in == 0:
            enlarge_in = 1 << num_bits
            num_bits += 1

    def emit(w: str) -> None:
        if w in to_create:
            if ord(w[0]) < 256:
                write_zeros(num_bits)
                write_low_first(ord(w[0]), 8)
            else:
                write_low_first(1, num_bits)
                write_low_first(ord(w[0]), 16)
            del to_create[w]
            shrink()
        else:
            write_low_first(dictionary[w], num_bits)

    w = ""
    for ch in uncompressed:
        if ch not in dictionary:
            dictionary[ch] = dict_size
            dict_size += 1
            to_create[ch] = True
        wc = w + ch
        if wc in dictionary:
            w = wc
            continue
        emit(w)
        dictionary[wc] = dict_size
        dict_size += 1
        shrink()
        w = ch

    if w != "":
        emit(w)
        shrink()

    write_low_first(2, num_bits)

    while True:
        st["val"] = st["val"] << 1
        if st["pos"] == bits_per_char:
            data.append(chr(st["val"]))
            break
        st["pos"] += 1
    return "".join(data)


def encode_utf16_to_base64(utf16: str) -> str:
    """lz-string 1.3.3 的 compressToBase64：把 UTF-16 输出重排成 6bit base64。"""
    key = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/="
    out = []
    f = 0
    n = len(utf16)
    while f < n * 2:
        if f % 2 == 0:
            hi = ord(utf16[f // 2]) >> 8
            lo = ord(utf16[f // 2]) & 255
            nxt_hi = ord(utf16[f // 2 + 1]) >> 8 if f // 2 + 1 < n else None
        else:
            hi = ord(utf16[(f - 1) // 2]) & 255
            if (f + 1) // 2 < n:
                lo = ord(utf16[(f + 1) // 2]) >> 8
                nxt_hi = ord(utf16[(f + 1) // 2]) & 255
            else:
                lo = None
                nxt_hi = None
        f += 3
        s = hi >> 2
        lo_v = 0 if lo is None else lo
        o = (hi & 3) << 4 | (lo_v >> 4)
        nxt_v = 0 if nxt_hi is None else nxt_hi
        u = (lo_v & 15) << 2 | (nxt_v >> 6)
        a = nxt_v & 63
        if lo is None:
            u = a = 64
        elif nxt_hi is None:
            a = 64
        out.append(key[s]); out.append(key[o]); out.append(key[u]); out.append(key[a])
    return "".join(out)
