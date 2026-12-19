import sys
from app import config, server, versions


def main():
    config.load()
    try:
        http = server.LocalServer((server.HOST, server.PORT), server.Management)
    except OSError:
        raise SystemExit('管理端口 19764 已占用。若已启动，请回到原窗口或关闭原控制台后重新启动。')
    with http:
        print('DoL Launcher ·', http.origin, '· 游戏运行期间请保留此窗口。Ctrl+C 退出。', flush=True)
        if '--no-browser' not in sys.argv:
            versions.launch('', http.server_port)
        try:
            http.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            server.close_games()


if __name__ == '__main__':
    main()
