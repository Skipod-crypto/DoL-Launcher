"""Curated release metadata only. Never accept a client-supplied download URL."""
import hashlib
import json
import re
import tempfile
import threading
import zipfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from urllib.parse import unquote

from . import catalog, config, downloader, mods, util

# Repository, display name, allowed asset prefix, category, version encoded in filename.
SOURCES = {
    'ucb': ('site098/mysterious', 'UCB 通用战斗美化', 'default.zip', '美化包', False),
    'images': (catalog.SOURCES['chs']['repo'], '原版图片包', 'GameOriginalImagePack-', '基础图片', True),
    'switch': ('chris81605/DoL-BSA-Beauty-Switcher', 'BSA 多套美化切换器', 'DoL-BSA-Beauty-Switcher-', '美化工具', False),
    'quest': ('JohnLiao501/DoL-Quest-Assistant', '任务助手', 'DoLQuestAssistant-', '功能模组', False),
    'keys': ('Quqooo/DoL-Hotkeys', '快捷键', 'DoL-Hotkeys-', '功能模组', False),
    'backup': ('Quqooo/DoL-Advanced-Backup', '高级备份', 'AdvancedBackup-', '功能模组', False),
    'trace': ('ANLINSTUDIO/Degrees-of-Lewdity-Traceability-ModSourceDisplay', '模组来源追踪', 'Traceability-ModSourceDisplay-', '功能模组', False),
    'maple': ('MaplebirchLeaf/SCML-DOL-maplebirchFramework', '枫桦框架', 'maplebirch-', '前置框架', True),
    'chs': (catalog.SOURCES['chs']['repo'], '中文汉化', 'ModI18N-', '汉化', True),
}
PIN = {'ucb': '8e93d93f6a8ef2a7a59cf9a1f138c14d82a9706dccaf281a1cf4a7d132b49247'}
SNAPSHOT = Path(__file__).with_name('market.json')
# Frozen together: an edit to a public wiki cannot change an approved download.
WIKI = json.loads(SNAPSHOT.with_name('wiki-index.json').read_bytes())
ATTACHMENTS = json.loads(SNAPSHOT.with_name('wiki-downloads.json').read_bytes())
WIKI_ROWS = WIKI['items']
BY_REPO = {row['repo'].casefold(): i for i, row in enumerate(WIKI_ROWS)}
VARIANTS = {'【AUandrogynous】model':'中性模型', '【AUfemale】model':'女性模型',
            '【AUmale】model':'男性模型', 'inuno art+':'Art+ 扩展', 'Inuno':'主包'}
NOTES = {66:'三个模型选其一，需要 BeautySelectorAddon 2.x。',
         83:'需要 BeautySelectorAddon 2.x；Art+ 是扩展，不是主包。',
         8:'另需同一发行页的 StoneFreeHost 1.0.0，请先导入前置。',
         3:'需要 maplebirch ≥ 5.0.0。', 81:'需要 maplebirch ≥ 5.5.6。',
         87:'请核对 BeautySelectorAddon 和 maplebirch 前置。'}
MINIMUM = {0:'0.5.11.9', 86:'0.5.10.12'}
EXACT = {7:('0.5.11.9',), 8:('0.5.12.13',), 101:('0.5.8.10','0.5.11.9','0.5.12.13')}
_catalog = None
_refresh = threading.Lock()
_pending = set()
_lock = threading.Lock()


def parse(key, releases):
    repo, _, prefix, _, versioned = SOURCES[key]
    seen = set()
    items = []
    for rel in releases:
        if rel.get('draft') or (rel.get('prerelease') and key != 'ucb'):
            continue
        for a in rel['assets']:
            name = a['name']
            if key == 'ucb' and name != prefix:
                continue
            if key != 'ucb' and not (name.startswith(prefix) and name.endswith('.mod.zip')):
                continue
            if not re.fullmatch(r'[\w.-]{1,100}', name) or not 0 < a['size'] <= 256 << 20:
                continue
            url = a['browser_download_url']
            base = 'https://github.com/' + repo + '/releases/download/'
            if not url.startswith(base) or unquote(url[len(base):]) != rel['tag_name'] + '/' + name:
                continue
            digest = a.get('digest') or ('sha256:' + PIN.get(key, ''))
            if not re.fullmatch('sha256:[0-9a-f]{64}', digest):
                continue
            game = re.search(r'-(\d+\.\d+\.\d+\.\d+)(?:-|\.mod)', name) if versioned else None
            if versioned and not game:
                continue
            version = game[1] if game else ''
            if version in seen:
                continue
            seen.add(version)
            items.append(dict(file=name, url=url, sha256=digest[7:], size=a['size'], game=version,
                              tag=rel['tag_name'], date=(rel.get('published_at') or '')[:10]))
    return items


def refresh():
    global _catalog
    if not _refresh.acquire(False):
        raise ValueError('目录正在刷新，请稍后再试')
    try:
        data = dict(entries())
        repos = list(dict.fromkeys(s[0] for s in SOURCES.values()))
        warnings = []
        with ThreadPoolExecutor(max_workers=4) as pool:
            tasks = {r: pool.submit(catalog._get, f'{catalog.API}/repos/{r}/releases?per_page=6', 12) for r in repos}
            for key, (repo, label, *_) in SOURCES.items():
                try:
                    found = parse(key, tasks[repo].result())
                    if not found:
                        raise ValueError('无符合要求的附件')
                    old = [a for a in data.get(key, []) if a['game'] not in {x['game'] for x in found}]
                    data[key] = found + old
                except Exception as exc:
                    warnings.append(f'{label}：{exc}')
        _catalog = data
        return warnings
    finally:
        _refresh.release()


def entries():
    global _catalog
    if _catalog is None:
        _catalog = json.loads(SNAPSHOT.read_text(encoding='utf8')) if SNAPSHOT.exists() else {}
    return _catalog


def wiki_options(v):
    game = v.get('game_version') or ''
    for a in ATTACHMENTS:
        i = a['index']
        row = WIKI_ROWS[i]
        repo = row['repo']
        if a['repo'] != repo or not re.fullmatch(r'[\w.-]+/[\w.-]+', repo):
            continue
        if i in EXACT and game not in EXACT[i]:
            continue
        if i in MINIMUM and catalog.parse_version(game) < catalog.parse_version(MINIMUM[i]):
            continue
        if not re.fullmatch('[0-9a-f]{64}', a['sha256']) or not 0 < a['size'] <= 256 << 20:
            continue
        base = f'https://github.com/{repo}/releases/download/'
        if not a['url'].startswith(base) or unquote(a['url'][len(base):]) != a['tag']+'/'+a['file']:
            continue
        key = f'wiki-{i}'
        kind = '外观与界面' if row['visual'] else '功能模组'
        if i in (66,83):
            kind = '美化包'
        label = row['name']
        if a['boot'] in VARIANTS:
            label += ' · ' + VARIANTS[a['boot']]
        token = hashlib.sha256((key + ':' + a['sha256']).encode()).hexdigest()
        yield dict(a, key=key, label=label, kind=kind, token=token, hint=NOTES.get(i,''),
                   game=game if i in EXACT else '≥ '+MINIMUM[i] if i in MINIMUM else '')


def options(v):
    data = entries()
    for key, (repo, label, _, kind, versioned) in SOURCES.items():
        for a in data.get(key, []):
            if versioned and a['game'] != v.get('game_version'):
                continue
            token = hashlib.sha256((key + ':' + a['sha256']).encode()).hexdigest()
            yield dict(a, key=key, repo=repo, label=label, kind=kind, token=token)
    yield from wiki_options(v)


def listing(v, update=False):
    warnings = refresh() if update else []
    items = list(options(v))
    with mods.lock:
        files, state = mods._files(v), mods._state(v)
        known = {files[mid].name.split('-', 1)[0]:mid for mid in mods._ordered(state, files)
                 if files[mid].parent == mods._dir(v) / 'packages'}
    covered = set()
    for a in items:
        a.pop('url')
        a['mid'] = known.get(a['sha256'][:16], '')
        a['enabled'] = a['mid'] in state['enabled']
        i = a.get('index', BY_REPO.get(a['repo'].casefold()))
        if i is not None:
            covered.add(i)
            row = WIKI_ROWS[i]
            a.update(index=i, author=row['author'], link=row['link'], alias=row['name'])
    pinned = {a['index'] for a in ATTACHMENTS} | {BY_REPO.get(s[0].casefold()) for s in SOURCES.values()}
    for i, row in enumerate(WIKI_ROWS):
        if i not in covered:
            items.append(dict(index=i, label=row['name'], author=row['author'], repo=row['repo'],
                              link=row['link'], kind='外观与界面' if row['visual'] else '模组',
                              reason='没有匹配当前游戏版本的附件' if i in pinned else '未核验可直装附件'))
    missing = [s[1] for k, s in SOURCES.items() if s[4] and not any(a.get('key') == k for a in items)]
    return dict(items=items, warnings=warnings, missing=missing, wikiCount=len(WIKI_ROWS), revision=WIKI['revision'])


def validate(path, a):
    if path.stat().st_size != a['size'] or util.sha256_of(path) != a['sha256']:
        raise ValueError('附件大小或 SHA-256 不符，已拒绝导入')
    with zipfile.ZipFile(path) as z:
        files = z.infolist()
        if len(files) > 100000 or sum(i.file_size for i in files) > 1 << 30:
            raise ValueError('附件解压规模异常')
        if z.namelist().count('boot.json') != 1 or z.getinfo('boot.json').file_size > 4 << 20:
            raise ValueError('不是可独立加载的模组 ZIP')
        if any(i.flag_bits & 1 or ':' in i.filename or '\\' in i.filename or
               any(p in ('', '.', '..') for p in i.filename.rstrip('/').split('/')) for i in files):
            raise ValueError('模组路径不安全或存在加密文件')
        boot = util.parse_json5(z.read('boot.json').decode('utf-8-sig'))
        if not isinstance(boot, dict) or not isinstance(boot.get('name'), str) or not boot['name'].strip():
            raise ValueError('缺少有效模组信息')
        if 'boot' in a and boot['name'] != a['boot']:
            raise ValueError('模组名称与发行记录不一致')
        if z.testzip():
            raise ValueError('ZIP 校验失败')
    return boot


def install(v, token, task):
    a = next((x for x in options(v) if x['token'] == token), None)
    if not a:
        raise ValueError('附件不匹配当前游戏或目录已更新，请重新选择')
    if not a['url'].startswith('https://github.com/' + a['repo'] + '/releases/download/') or not re.fullmatch(r'[\w.+-]{1,100}\.zip', a['file']):
        raise ValueError('非授权附件')
    pair = (v['id'], token)
    with _lock:
        if pair in _pending:
            raise ValueError('此包正在下载')
        _pending.add(pair)
    state = downloader.TASKS[task] = dict(status='starting')

    def worker():
        try:
            def limit(progress):
                if progress['done'] > a['size']:
                    raise ValueError('附件超出发行大小')
            with tempfile.TemporaryDirectory(dir=config.DATA_DIR) as temp:
                path = downloader.download(a['url'], Path(temp)/a['file'], config.load()['download']['mirrors'], task, limit)
                state.update(status='verifying')
                boot = validate(path, a)
                with config._lock:
                    if not config.find_version(v['id']):
                        raise ValueError('目标版本已移出列表')
                    mid = mods.install(v, path)
            state.update(status='complete', id=v['id'], mid=mid, label=boot['name'], percent=100)
        except Exception as exc:
            state.update(status='failed', error=str(exc))
        finally:
            with _lock:
                _pending.discard(pair)
    threading.Thread(target=worker, daemon=False).start()
    return {'task':task}
