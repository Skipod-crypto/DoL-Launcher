"""Local management API and independent, read-only game origins."""
import json
import mimetypes
import os
import re
import shutil
import tempfile
import threading
import uuid
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from urllib.parse import unquote, urlsplit

from . import catalog, config, downloader, market, mods, saves, util, versions

HOST = '127.0.0.1'
PORT = 19764
UI = config.APP_DIR / 'ui'
ASSETS = {}
GAMES = {}
LOCK = threading.RLock()


class LocalServer(ThreadingHTTPServer):
    allow_reuse_address = False
    request_queue_size = 64

    @property
    def origin(self):
        return f'http://{HOST}:{self.server_port}'


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def headers_for(self, mime, length, **headers):
        self.send_response(200)
        self.send_header('Content-Type', mime)
        self.send_header('Content-Length', str(length))
        self.send_header('Cache-Control', 'no-store')
        self.send_header('X-Content-Type-Options', 'nosniff')
        self.send_header('Referrer-Policy', 'same-origin')
        for k, v in headers.items():
            self.send_header(k.replace('_', '-'), v)
        self.end_headers()

    def reply(self, raw, mime='application/json; charset=utf-8', **headers):
        if not isinstance(raw, bytes):
            raw = json.dumps(raw, allow_nan=False).encode()
        self.headers_for(mime, len(raw), **headers)
        if self.command != 'HEAD':
            self.wfile.write(raw)

    def file(self, path, **headers):
        if not path or not path.is_file():
            return self.send_error(404)
        mime = {'.js':'text/javascript', '.css':'text/css', '.html':'text/html; charset=utf-8'}.get(path.suffix.lower())
        with path.open('rb') as f:
            self.headers_for(mime or mimetypes.guess_type(path.name)[0] or 'application/octet-stream', os.fstat(f.fileno()).st_size, **headers)
            if self.command != 'HEAD':
                shutil.copyfileobj(f, self.wfile, 256 * 1024)

    def valid_host(self):
        return self.headers.get('Host') == f'{HOST}:{self.server.server_port}'

    def do_GET(self):
        if not self.valid_host():
            return self.send_error(403)
        try:
            self.get(unquote(urlsplit(self.path).path))
        except (ConnectionError, TimeoutError):
            pass
        except (OSError, ValueError, KeyError):
            self.send_error(404)

    do_HEAD = do_GET


class Game(Handler):
    def get(self, path):
        v = self.server.version
        root = Path(v['path']).resolve()
        if path == '/modList.json':
            return self.reply(mods.manifest(v))
        match = re.fullmatch(r'/mods/([0-9a-f]{24})\.zip', path)
        if match:
            return self.file(mods.resolve_zip(v, match[1]))
        if path == '/_bridge':
            return self.reply(b'<!doctype html><script src="/_bridge.js"></script>', 'text/html',
                              Content_Security_Policy=f"default-src 'none'; script-src 'self'; frame-ancestors {self.server.manager}")
        if path == '/_bridge.js':
            js = (config.APP_DIR / 'bridge.js').read_text(encoding='utf8')
            return self.reply(js.replace('__MANAGER_ORIGIN__', self.server.manager).encode(), 'text/javascript')
        rel = path[1:] or versions.GAME_FILE
        if rel != versions.GAME_FILE and not rel.startswith(('img/', 'audio/', 'fonts/', 'css/', 'js/')):
            return self.send_error(404)
        if any(p in ('', '.', '..') or os.path.isreserved(p) for p in rel.split('/')) or '\\' in rel or ':' in rel:
            return self.send_error(404)
        target = (root / rel).resolve()
        if root not in target.parents or target != root / rel:
            return self.send_error(404)
        self.file(target)


def game_server(v, manager):
    with LOCK:
        if v['id'] not in GAMES:
            try:
                srv = LocalServer((HOST, v['port']), Game)
            except OSError as exc:
                raise ValueError(f"端口 {v['port']} 不可用，未切换存档位置。请关闭占用程序。") from exc
            srv.version, srv.manager = v, manager
            GAMES[v['id']] = srv
            threading.Thread(target=srv.serve_forever, args=(0.1,), daemon=True).start()
        return GAMES[v['id']]


def close_games():
    for srv in list(GAMES.values()):
        srv.shutdown()
        srv.server_close()
    GAMES.clear()


def releases(source):
    output = []
    for rel in catalog.list_releases(source):
        choices = []
        for asset in catalog.classify_assets(source, rel['assets']):
            if not asset['installable'] or not asset['url'].startswith('https://github.com/' + catalog.SOURCES[source]['repo'] + '/releases/download/'):
                continue
            token = uuid.uuid4().hex
            ASSETS[token] = (source, rel['tag'], asset)
            choices.append(dict(token=token, **asset))
        if choices:
            output.append(dict(tag=rel['tag'], published=rel['published'], assets=choices))
    return output


def local_path(body):
    path = Path(body['path'].strip().strip('"'))
    if not path.is_absolute() or str(path).startswith('\\\\') or not path.exists():
        raise ValueError('请选择存在的本机绝对路径')
    return path.resolve()


def install(body):
    task = uuid.uuid4().hex
    state = downloader.TASKS[task] = dict(status='starting')

    def step(status, message):
        state.update(status=status, message=message)

    def worker():
        try:
            with tempfile.TemporaryDirectory(dir=config.DATA_DIR) as tmp:
                if body.get('token'):
                    source, tag, asset = ASSETS[body['token']]
                    name, variant = Path(asset['name']).stem, asset['variant']
                    mirrors = config.load()['download']['mirrors'] if asset['digest'].startswith('sha256:') else ['']
                    path = downloader.download(asset['url'], Path(tmp) / 'game.zip', mirrors, task)
                    step('verifying', '校验下载文件')
                    if path.stat().st_size != asset['size'] or (asset['digest'] and asset['digest'] != 'sha256:' + util.sha256_of(path)):
                        raise ValueError('下载文件大小或 SHA-256 校验失败')
                else:
                    path = local_path(body)
                    if path.suffix.lower() != '.zip':
                        raise ValueError('只支持 ZIP 格式')
                    name, source, tag, variant = path.stem, 'local', '', ''
                entry = versions.install_from_zip(path, name, source, tag, variant, step)
            state.update(status='complete', id=entry['id'], percent=100)
        except Exception as exc:
            state.update(status='failed', error=str(exc))
    threading.Thread(target=worker, daemon=False).start()
    return {'task': task}


def pick(kind):
    import tkinter as tk
    from tkinter import filedialog
    root = tk.Tk()
    root.withdraw()
    root.attributes('-topmost', True)
    try:
        if kind == 'folder':
            return filedialog.askdirectory(parent=root, mustexist=True)
        return filedialog.askopenfilename(parent=root, filetypes=[(kind.upper(), '*.' + kind)])
    finally:
        root.destroy()


def api(op, body, server):
    if op == 'state':
        cfg = config.load()
        return dict(versions=versions.list_versions(), last_opened=cfg['last_opened'], edge=versions.edge_exe(),
                    backup_dir=str(config.BACKUPS_DIR), settings=dict(window_size=cfg['browser']['window_size'],
                    mirrors='\n'.join(filter(None, cfg['download']['mirrors']))))
    if op == 'settings':
        size = body['window_size'].strip()
        if not re.fullmatch(r'\d{3,4},\d{3,4}', size):
            raise ValueError('窗口大小格式示例：1440,900')
        mirrors = [s.strip() for s in body['mirrors'].splitlines() if s.strip()]
        if any(not re.fullmatch(r'https://[\w.-]+(?:/[\w./-]*)?', m) for m in mirrors):
            raise ValueError('仅支持 HTTPS 镜像地址')
        config.update(browser={'window_size':size}, download={'mirrors':[''] + mirrors})
        return
    if op == 'pick':
        return {'path':pick(body['kind']) or ''}
    if op == 'scan':
        root = local_path(body)
        return versions.scan_dirs([str(root)], 1 if root.parent == root else 3)
    if op == 'catalog':
        return releases(body['source'])
    if op == 'install':
        return install(body)
    if op == 'task':
        return downloader.TASKS[body['task']].copy()
    if op == 'backups':
        return saves.listing()
    if op == 'importSave':
        return saves.import_save(local_path(body))
    if op == 'quit':
        if any(t['status'] not in ('failed', 'complete') for t in downloader.TASKS.copy().values()):
            raise ValueError('安装尚未结束，请稍后退出')
        threading.Thread(target=server.shutdown, daemon=True).start()
        return
    with config._lock:
        if op == 'register':
            root = local_path(body)
            return versions.register(root, root.name, 'external')
        vid = body['id']
        v = config.find_version(vid)
        if not v:
            raise ValueError('未找到版本，请刷新')
        if op == 'rename':
            items = config.get_versions()
            name = body['name'].strip()
            if not name:
                raise ValueError('版本名称不能为空')
            next(i for i in items if i['id'] == vid)['name'] = name[:160]
            return config.set_versions(items)
        if op == 'forget':
            return versions.forget_version(vid)
        if op in ('bridge', 'launch'):
            srv = game_server(v, server.origin)
            if op == 'bridge':
                return {'url':srv.origin + '/_bridge'}
            if not (Path(v['path']) / versions.GAME_FILE).is_file():
                raise ValueError('游戏文件已移动')
            return versions.launch(vid, v['port'])
    if op == 'market':
        return market.listing(v, body.get('refresh') is True)
    if op == 'downloadMod':
        return market.install(v, body['token'], uuid.uuid4().hex)
    if op == 'mods':
        return mods.inspect_mods(v)
    if op == 'mod':
        if body['action'] == 'install':
            return mods.install(v, local_path(body))
        return mods.change(v, body['mid'], body['action'])
    if op == 'backup':
        return saves.backup(v, body['snapshot'])
    if op == 'restore':
        return saves.restore(body['key'])
    raise ValueError('未知操作')


class Management(Handler):
    def get(self, path):
        if path in ('/', '/app.js', '/style.css'):
            policy = "default-src 'self'; style-src 'self' 'unsafe-inline'; frame-src http://127.0.0.1:*; frame-ancestors 'none'; object-src 'none'; base-uri 'none'"
            return self.file(UI / (path[1:] or 'index.html'), Content_Security_Policy=policy)
        if path.startswith('/files/') and self.headers.get('Sec-Fetch-Site') == 'same-origin':
            key = path[7:]
            return self.reply(saves.verified(key, 'file'), 'application/octet-stream', Content_Disposition=f'attachment; filename="DoL-{key}.save"')
        self.send_error(404)

    def do_POST(self):
        if not (self.valid_host() and self.path.startswith('/api/') and self.headers.get('Origin') == self.server.origin
                and self.headers.get('X-Launcher') == '1' and self.headers.get_content_type() == 'application/json'):
            return self.send_error(403)
        try:
            length = int(self.headers.get('Content-Length', '0'))
            if not 0 < length <= 64 << 20:
                raise ValueError('请求为空或超过 64 MiB')
            data = api(self.path[5:], json.loads(self.rfile.read(length)), self.server)
            self.reply(dict(ok=True, data=data))
        except (BrokenPipeError, ConnectionResetError):
            pass
        except Exception as exc:
            self.reply(dict(ok=False, error=str(exc)))
