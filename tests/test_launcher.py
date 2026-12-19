import json
import os
from pathlib import Path
import subprocess
import tempfile
import threading
import unittest
from unittest.mock import patch
from urllib.error import HTTPError
from urllib.request import Request, urlopen
import zipfile

from app import config, mods, saves, server, util, versions


class LauncherTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory(dir=config.ROOT_DIR, ignore_cleanup_errors=True)
        self.addCleanup(tmp.cleanup)
        self.root = p = Path(tmp.name)
        context = patch.multiple(config, DATA_DIR=p, VERSIONS_DIR=p/'versions', CONFIG_PATH=p/'config.json',
                                 PROFILE_DIR=p/'profile', BACKUPS_DIR=p/'backups')
        context.start()
        self.addCleanup(context.stop)
        self.addCleanup(server.close_games)
        config.ensure_dirs()
        self.package = p/'test.zip'
        with zipfile.ZipFile(self.package, 'w') as z:
            z.writestr('game/'+versions.GAME_FILE, '<title>TEST</title> modDataValueZipList')
            z.writestr('game/img/sample.png', b'image')
        self.v = versions.install_from_zip(self.package, '第一版', 'local', '')

    def manager(self, handler=server.Management):
        srv = server.LocalServer((server.HOST, 0), handler)
        self.addCleanup(srv.server_close)
        self.addCleanup(srv.shutdown)
        threading.Thread(target=srv.serve_forever, args=(0.1,), daemon=True).start()
        return srv.origin

    def test_registration(self):
        versions.forget_version(self.v['id'])
        other = versions.install_from_zip(self.package, '第二版', 'local', '')
        self.assertNotEqual(other['port'], self.v['port'])
        self.assertEqual(versions.register(Path(self.v['path']), '旧'), self.v)

    def test_unsafe_zip(self):
        with zipfile.ZipFile(self.root/'bad.zip', 'w') as z:
            z.writestr('../evil', b'bad')
        with self.assertRaises(ValueError):
            versions.install_from_zip(self.root/'bad.zip', 'bad', '', '')
        self.assertFalse((config.VERSIONS_DIR/'evil').exists())
        self.assertEqual(len(config.get_versions()), 1)

    def test_api(self):
        origin = self.manager()
        for asset in ['/', '/app.js', '/style.css']:
            with urlopen(origin+asset) as r:
                self.assertGreater(len(r.read()), 500)
        for src in ['https://example.org', origin]:
            req = Request(origin+'/api/state', b'{}', {'Content-Type':'application/json','Origin':src,'X-Launcher':'1'})
            if src == origin:
                with urlopen(req) as r:
                    self.assertEqual(json.load(r)['data']['versions'][0]['id'], self.v['id'])
            else:
                with self.assertRaises(HTTPError) as raised:
                    urlopen(req)
                self.assertEqual(raised.exception.code, 403)
                raised.exception.close()

    def test_game_and_mods(self):
        v = self.v
        base = server.game_server(v, self.manager()).origin
        for name in ('Goose', 'Other'):
            path = self.root/(name+'.zip')
            with zipfile.ZipFile(path, 'w') as z:
                z.writestr('boot.json', json.dumps({'name':name,'version':'1.0'}))
            mods.install(v, path)
        items = mods.inspect_mods(v)['items']
        self.assertEqual(sum(m['beauty'] for m in items), 1)
        self.assertEqual(mods.manifest(v), [])
        for m in items:
            mods.change(v,m['id'],'enable')
        mods.change(v,items[1]['id'],'up')
        with urlopen(base+'/modList.json') as r:
            urls = json.load(r)
        self.assertIn(items[1]['id'],urls[0])
        with urlopen(base+'/'+urls[0]) as r:
            self.assertTrue(r.read().startswith(b'PK'))
        mods.change(v,items[1]['id'],'disable')
        for route in [urls[0], 'img/%2e%2e/config.json', 'api/state', 'Mod/Other.zip']:
            with self.assertRaises(HTTPError) as raised:
                urlopen(base+'/'+route)
            raised.exception.close()
        with urlopen(base+'/') as r:
            self.assertIn(b'TEST',r.read())
        with urlopen(base+'/img/sample.png') as r:
            self.assertEqual(r.read(),b'image')

    def test_save_integrity(self):
        data = dict(format=1, saves=[dict(slot=1,data='样本')], details=[dict(slot=1)])
        key = saves.backup(self.v, data)['key']
        self.assertEqual(saves.restore(key), data)
        (config.BACKUPS_DIR/key/'slots.json').write_bytes(b'{}')
        with self.assertRaises(ValueError):
            saves.restore(key)
        self.assertEqual(util.compress_to_base64('测试🗂️'), 'tK2lXoy8G4Q7uPB/QAA=')
        path = self.root/'sample.save'
        path.write_bytes((util.compress_to_base64('{"id":"test","state":{}}')+'QAA=').encode())
        item = saves.import_save(path)
        self.assertEqual(saves.verified(item['key'],'file'), path.read_bytes())

    @unittest.skipUnless(os.environ.get('DOL_TEST_EDGE') == '1', 'optional Edge integration')
    def test_edge(self):
        # Test harness only: isolated Edge profile, synthetic records, ephemeral management port.
        versions.install_from_zip(self.package, '第二版', 'local', '')
        ready = threading.Event()
        results = []
        class Probe(server.Management):
            def get(self, path):
                if path == '/app.js':
                    js = (server.UI/'app.js').read_bytes() + b'\n' + (Path(__file__).parent/'probe.js').read_bytes()
                    return self.reply(js,'text/javascript')
                if path.startswith('/result/'):
                    results.append(path[8:]); ready.set(); return self.reply({})
                return super().get(path)
        url = self.manager(Probe)
        with subprocess.Popen([versions.edge_exe(), '--headless=new', '--no-first-run', '--disable-background-networking',
                               '--no-default-browser-check', '--disable-extensions', '--user-data-dir='+str(config.PROFILE_DIR), url],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL) as proc:
            try:
                self.assertTrue(ready.wait(35), f'Edge timeout, code={proc.poll()}')
                self.assertEqual(results,['ok'])
            finally:
                if proc.poll() is None:
                    proc.terminate()
                proc.wait(timeout=10)


if __name__ == '__main__':
    unittest.main()
