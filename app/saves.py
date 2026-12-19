"""Immutable slot snapshots and byte-preserving archives of game exports."""
import hashlib
import json
import os
import re
import time
import uuid
from pathlib import Path

from . import config, util


def validate(snapshot):
    if not isinstance(snapshot, dict) or snapshot.get('format') != 1:
        raise ValueError('不支持的存档格式')
    for store in ('saves', 'details'):
        rows = snapshot.get(store)
        if not isinstance(rows, list) or len(rows) > 10000:
            raise ValueError('存档列表错误')
        slots = set()
        for row in rows:
            if not isinstance(row, dict) or type(row.get('slot')) not in (int, str) or row['slot'] in slots:
                raise ValueError('存档槽位缺失或重复')
            slots.add(row['slot'])
    return snapshot


def _store(name, kind, raw, count, vid=''):
    key = uuid.uuid4().hex
    folder = config.BACKUPS_DIR / key
    folder.mkdir(parents=True, exist_ok=False)
    path = folder / ('game.save' if kind == 'file' else 'slots.json')
    meta = dict(key=key, name=name, kind=kind, version_id=vid, count=count,
                created=time.strftime('%Y-%m-%d %H:%M:%S'), size=len(raw),
                sha256=hashlib.sha256(raw).hexdigest())
    with path.open('xb') as out:
        out.write(raw)
        out.flush()
        os.fsync(out.fileno())
    if util.sha256_of(path) != meta['sha256']:
        raise IOError('快照回读校验失败')
    tmp = folder / 'meta.tmp'
    tmp.write_text(json.dumps(meta, ensure_ascii=False, indent=2), encoding='utf8')
    tmp.rename(folder / 'meta.json')
    return meta


def backup(v, snapshot):
    validate(snapshot)
    raw = json.dumps(snapshot, ensure_ascii=True, allow_nan=False, separators=(',', ':')).encode()
    return _store(v['name'], 'slots', raw, len(snapshot['saves']), v['id'])


def import_save(path: Path):
    if path.suffix.lower() != '.save' or not path.is_file() or path.stat().st_size > 8 << 20:
        raise ValueError('请选择不超过 8 MiB 的 .save')
    raw = path.read_bytes()
    record = json.loads(util.decompress_from_base64(raw.decode('utf-8-sig')))
    if not isinstance(record, dict) or not isinstance(record.get('state'), dict) or not record.get('id'):
        raise ValueError('无法识别该存档的 id / state')
    return _store(path.name, 'file', raw, 1)


def listing():
    entries = []
    for path in config.BACKUPS_DIR.glob('*/meta.json'):
        try:
            item = json.loads(path.read_text(encoding='utf8'))
            if item['key'] == path.parent.name and isinstance(item['created'], str):
                entries.append(item)
        except (OSError, ValueError, TypeError, KeyError):
            continue
    return sorted(entries, key=lambda row: row['created'], reverse=True)


def verified(key, kind):
    if not re.fullmatch('[a-f0-9]{32}', key):
        raise ValueError('无效的备份编号')
    folder = config.BACKUPS_DIR / key
    item = json.loads((folder / 'meta.json').read_text(encoding='utf8'))
    if item['kind'] != kind or item['key'] != key:
        raise ValueError('备份类型不匹配')
    raw = (folder / ('game.save' if kind == 'file' else 'slots.json')).read_bytes()
    if hashlib.sha256(raw).hexdigest() != item['sha256']:
        raise ValueError('SHA-256 不匹配，拒绝读取损坏的备份')
    return raw


def restore(key):
    return validate(json.loads(verified(key, 'slots')))
