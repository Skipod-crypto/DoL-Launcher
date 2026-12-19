"""Per-version overlay; never change the registered game's files."""
import base64
import hashlib
import io
import json
import mmap
import re
import shutil
import threading
from functools import lru_cache
from pathlib import Path

from . import config, util, versions

lock = threading.RLock()
BEAUTY = re.compile(r'美化|特写|外观|beauty|beautif|imagepack|hikari|besc|goose|sakura.ui|combat.?sprite|\bucb\b|au(?:androgynous|female|male)|inuno|clothesicon|litterpc|npc.avatar|dolgameui|angelhalos|nailart|specialpose|dynamicest|neoui', re.I)


def _info(boot, filename=''):
    name = str(boot['name'])
    return dict(name=name, version=str(boot.get('version', '?')),
                beauty=bool(BEAUTY.search(name + ' ' + filename + str(boot.get('nickName', '')))))


@lru_cache(maxsize=12)
def _embedded(html, stamp):
    result = []
    with html.open('rb') as f, mmap.mmap(f.fileno(), 0, access=mmap.ACCESS_READ) as data:
        match = re.search(rb'window\.modDataValueZipList\s*=\s*\[\s*["\']UEs', data)
        if not match:
            return result
        end = data.find(b']', match.end())
        for part in re.compile(rb'["\'](UEs[A-Za-z0-9+/=]+)["\']').finditer(data, match.end()-4, end):
            try:
                boot = util.read_boot(io.BytesIO(base64.b64decode(part[1])))
                if boot:
                    result.append(_info(boot))
            except (ValueError, RuntimeError):
                continue
    return result


def _dir(v):
    return config.DATA_DIR / 'mod-library' / v['id']


def _state(v):
    path = _dir(v) / 'order.json'
    return json.loads(path.read_text(encoding='utf8')) if path.exists() else dict(order=[], enabled=[], hidden=[])


def _save(v, state):
    folder = _dir(v)
    folder.mkdir(parents=True, exist_ok=True)
    temp = folder / 'order.tmp'
    temp.write_text(json.dumps(state, indent=2), encoding='utf8')
    temp.replace(folder / 'order.json')


def _files(v):
    root = Path(v['path'])
    result = {}
    for folder in [root / 'Mod', root / 'mods', _dir(v) / 'packages']:
        if folder.resolve() != folder.absolute() or not folder.is_dir():
            continue
        for path in sorted(folder.glob('*.zip')):
            if path.is_file() and not path.is_symlink():
                mid = hashlib.sha256(str(path).casefold().encode()).hexdigest()[:24]
                result[mid] = path
    return result


def _ordered(state, files):
    return [key for key in dict.fromkeys(state['order'] + list(files))
            if key in files and key not in state['hidden']]


def inspect_mods(v):
    with lock:
        state, files = _state(v), _files(v)
    html = Path(v['path']) / versions.GAME_FILE
    embedded = _embedded(html, html.stat().st_mtime_ns) if html.is_file() else []
    warnings = [] if v.get('has_modloader') else ['未检测到 ModLoader；外部模组可能不会加载。']
    active = {m['name']: m['version'] for m in embedded}
    items = []
    for mid in _ordered(state, files):
        path = files[mid]
        boot = util.read_boot(path)
        item = _info(boot or {'name':path.stem}, path.name)
        item.update(id=mid, file=path.name, enabled=mid in state['enabled'], warnings=[])
        items.append(item)
        if not boot:
            item['warnings'].append('未识别 boot.json，不可启用')
            continue
        if item['name'] in active:
            item['warnings'].append('与内嵌或更早加载的模组同名，可能覆盖')
        for dep in boot.get('dependenceInfo') or []:
            name = dep.get('modName') if isinstance(dep, dict) else None
            if not name or name in ('ModLoader', 'Game', 'SugarCube'):
                continue
            need = str(dep.get('version', '*'))
            if name not in active:
                item['warnings'].append(f'前置未识别：{name} {need}')
            elif re.fullmatch(r'\d+(\.\d+)+', need) and active[name] != need:
                item['warnings'].append(f'{name} 要求 {need}，当前 {active[name]}')
        if item['enabled']:
            active[item['name']] = item['version']
    return dict(items=items, embedded=embedded, warnings=warnings)


def install(v, path):
    if path.suffix.lower() != '.zip' or not util.read_boot(path):
        raise ValueError('请选择包含 boot.json 的模组 ZIP，而不是整合包')
    with lock:
        folder = _dir(v) / 'packages'
        folder.mkdir(parents=True, exist_ok=True)
        digest = util.sha256_of(path)
        target = folder / (digest[:16] + '-' + path.name[:100].removesuffix('.zip') + '.zip')
        if target.exists() and (target.is_symlink() or util.sha256_of(target) != digest):
            raise ValueError('已存在同名但内容不同的副本，未覆盖')
        if not target.exists():
            tmp = target.with_suffix('.tmp')
            shutil.copyfile(path, tmp)
            tmp.replace(target)
        state = _state(v)
        mid = next(k for k, p in _files(v).items() if p == target)
        if mid in state['hidden']:
            state['hidden'].remove(mid)
        _save(v, state)
        return mid


def change(v, mid, action):
    with lock:
        state, files = _state(v), _files(v)
        order = state['order'] = _ordered(state, files)
        if mid not in order:
            raise ValueError('模组不存在')
        enabled = state['enabled']
        if action == 'enable':
            if not util.read_boot(files[mid]):
                raise ValueError('无法读取 boot.json')
            if mid not in enabled:
                enabled.append(mid)
        elif action in ('disable', 'remove'):
            if mid in enabled:
                enabled.remove(mid)
            if action == 'remove':
                state['hidden'].append(mid)
        elif action in ('up', 'down'):
            i = order.index(mid)
            j = i + (1 if action == 'down' else -1)
            if 0 <= j < len(order):
                order[i], order[j] = order[j], order[i]
        else:
            raise ValueError('未知模组操作')
        _save(v, state)


def manifest(v):
    with lock:
        state = _state(v)
        return [f'mods/{mid}.zip' for mid in _ordered(state, _files(v)) if mid in state['enabled']]


def resolve_zip(v, mid):
    with lock:
        return _files(v).get(mid) if mid in _state(v)['enabled'] else None
