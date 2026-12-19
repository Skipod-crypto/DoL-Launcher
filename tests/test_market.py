import io
import hashlib
import tempfile
import threading
import unittest
import zipfile
from pathlib import Path
from unittest.mock import patch

from app import config, market, mods, downloader, server


class MarketTests(unittest.TestCase):
    def test_selection(self):
        current = {'game_version':'0.5.12.13'}
        items = list(market.options(current))
        self.assertEqual(len([a for a in items if a['key'] in market.SOURCES]), 9)
        self.assertTrue(all(not x['game'] or x['game'].startswith('≥ ') or x['game']==current['game_version'] for x in items))
        token = next(x['token'] for x in items if x['key']=='images')
        for bad in [token, 'https://example.org/arbitrary.zip']:
            with self.assertRaises(ValueError):
                market.install({'game_version':'0.5.8.10'},bad,'unused')

    def test_wiki(self):
        with tempfile.TemporaryDirectory(dir=config.ROOT_DIR) as root, patch.object(config,'DATA_DIR',Path(root)):
            v=dict(id='one',path=root,game_version='0.5.12.13')
            rows=market.listing(v)['items']
            self.assertEqual({r['index'] for r in rows if 'index' in r},set(range(107)))
            self.assertEqual(len([r for r in rows if r.get('index')==66 and r.get('token')]),3)
            self.assertTrue(all('url' not in r for r in rows))
            self.assertEqual(len(set(r['token'] for r in rows if r.get('token'))),len(list(market.options(v))))
            for r in rows:
                if 'link' in r:
                    self.assertRegex(r['link'],r'^https://github\.com/[\w.-]+/[\w.-]+(?:/[\w./-]*)?$')
            self.assertFalse(any(a.get('index') in (0,8,86) for a in market.options(dict(v,game_version='0.5.8.10'))))
            link=next(r['link'] for r in rows if not r.get('token'))
            with self.assertRaises(ValueError):
                market.install(v,link,'unused')

    def test_download(self):
        blob=io.BytesIO()
        with zipfile.ZipFile(blob,'w') as z:
            z.writestr('boot.json','{"name":"Fixture","version":"1"}')
        raw=blob.getvalue()
        item=dict(market.entries()['ucb'][0],size=len(raw),sha256=hashlib.sha256(raw).hexdigest())
        with tempfile.TemporaryDirectory(dir=config.ROOT_DIR) as root:
            p=Path(root)
            v=dict(id='one',path=root)
            def download(url,path,*args):
                path.write_bytes(raw)
                return path
            with patch.object(config,'DATA_DIR',p), patch.object(config,'find_version',return_value=v), \
                    patch.object(config,'load',return_value={'download':{'mirrors':['']}}), \
                    patch.object(market,'_catalog',{'ucb':[item]}), patch.object(downloader,'download',download), \
                    patch.object(threading.Thread,'start',lambda t:t.run()):
                a=market.listing(v)['items'][0]
                def get():
                    task=server.api('downloadMod',dict(id='one',token=a['token']),None)['task']
                    return downloader.TASKS.pop(task)
                first=get()
                self.assertEqual(first['status'],'complete',first)
                self.assertEqual(get()['mid'],first['mid'])
                self.assertEqual(len(mods._files(v)),1)
                self.assertFalse(mods.manifest(v))
                self.assertFalse(mods._files(dict(v,id='two')))
                item['sha256']='0'*64
                a=market.listing(v)['items'][0]
                self.assertIn('SHA-256',get()['error'])
                self.assertEqual(len(mods._files(v)),1)
