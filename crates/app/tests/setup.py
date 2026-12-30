# Setup, update and removal with the real program, under another name and in another folder, so nothing real is touched. The app that is
# installed carries the test switch. GitHub is played by a little server on this PC.
#   python crates/app/tests/setup.py [names of tests]      EXE and WORK as in e2e.py
import hashlib, http.server, json, os, subprocess, sys, threading, time, winreg
HERE = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, HERE)
import e2e
from e2e import *
sys.path.insert(0, os.path.join(ROOT, 'installer'))
from build import make
TESTS = []
def test(f): TESTS.append(f); return f
NAME = 'Loud Test'
KEY = rf'Software\Microsoft\Windows\CurrentVersion\Uninstall\{NAME}'
LINK = os.path.expandvars(rf'%APPDATA%\Microsoft\Windows\Start Menu\Programs\{NAME}.lnk')
def entry():
    try:
        with winreg.OpenKey(winreg.HKEY_CURRENT_USER, KEY) as k: return {winreg.EnumValue(k, i)[0]: winreg.EnumValue(k, i)[1] for i in range(winreg.QueryInfoKey(k)[1])}
    except FileNotFoundError: return None
def runs(cmd, most=60):
    h, _ = hidden(cmd); c = ended(h, most); assert c is not None, f'{cmd[0]} never ended'; return c
def gone(p, most=20):
    end = time.time() + most
    while os.path.exists(p):
        assert time.time() < end, f'{p} is still there: {os.listdir(p) if os.path.isdir(p) else ""}'; time.sleep(0.1)

def no_entry(most=5):
    """The entry in Windows' list of programs is the last thing the removal takes away."""
    end = time.time() + most
    while entry() is not None: assert time.time() < end, f'it is still in the list of programs: {entry()}'; time.sleep(0.02)

class Place:
    """A folder for one test: the setup, where it installs to, and where the app keeps its things."""
    def __init__(self, name, *more):
        self.f = folder(name); self.data = os.path.join(self.f, 'data'); self.to = os.path.join(self.f, 'Installed here'); self.door = f'wl-door-{name}'
        os.makedirs(self.data); ready(self.data)
        self.exe = os.path.join(self.to, 'why-is-this-so-loud.exe')
        self.args = ['--lab-dir', self.data, '--lab-door', self.door, '--made-up=all', *more]
        self.setup = make(EXE, os.path.join(self.f, 'loud-setup.exe'), NAME=NAME, FOLDER=NAME, ARGS=' '.join(f'$\\"{a}$\\"' for a in self.args))
    def install(self, *how): return runs([self.setup, *how, f'/D={self.to}'] if ' ' not in self.to else f'"{self.setup}" {" ".join(how)} /D={self.to}')
    def remove(self, *how): return runs([os.path.join(self.to, 'uninstall.exe'), '/S', *how])
    def log(self): return open(os.path.join(self.data, 'log.txt'), encoding='utf-8').read()

@test
def setup_and_removal():
    assert entry() is None and not os.path.exists(LINK), 'something is left from another test'
    p = Place('setup'); print(f'   setup {os.path.getsize(p.setup) / 1e6:.2f} MB')
    eq(p.install('/S'), 0)
    e = entry(); eq((e['DisplayName'], e['InstallLocation'], e['QuietUninstallString']), (NAME, p.to, f'"{p.to}\\uninstall.exe" /S')); assert e['EstimatedSize'] > 500, e
    assert os.path.exists(p.exe) and os.path.exists(LINK); eq(sorted(os.listdir(p.to)), ['LICENSE', 'uninstall.exe', 'why-is-this-so-loud.exe'])
    time.sleep(1)
    try: Door(p.door, 0.5); raise AssertionError('a silent setup started the app')
    except RuntimeError: pass
    # While it runs: closed in a friendly way, replaced, and started again quietly.
    h, _ = hidden([p.exe, *p.args, '--quiet']); d = Door(p.door); d('cmd', cmd='start-with-windows', **{'with': True}); first = d('times')['pid']; d.close(); time.sleep(0.5)
    t = time.time(); eq(p.install('/S'), 0); print(f'   replaced a running copy in {time.time() - t:.1f} s'); eq(ended(h, 5), 0)
    d = Door(p.door); assert d('times')['pid'] != first; eq(d('windows')['windows'], []); assert 'goodbye' in p.log() and 'without a goodbye' not in p.log()
    assert os.path.exists(os.path.join(p.data, 'run-entry.txt'))
    d.close(); time.sleep(0.5)
    p.remove(); gone(p.to); gone(LINK); no_entry()
    assert os.path.exists(os.path.join(p.data, 'settings.json')), 'nobody asked to delete the settings'; assert not os.path.exists(os.path.join(p.data, 'run-entry.txt'))
    try: Door(p.door, 0.5); raise AssertionError('it still runs')
    except RuntimeError: pass
    eq(p.install('/S'), 0); p.remove('/DELETEDATA'); gone(p.to); gone(p.data); no_entry()

@test
def takes_over_from_a_copy_that_was_only_tried_out():
    """Somebody has used the program from a folder of their own, with the start entry pointing there. Then they install it."""
    p = Place('takeover'); tried = os.path.join(p.f, 'try'); os.makedirs(tried); old = shutil.copy(EXE, os.path.join(tried, 'why-is-this-so-loud.exe'))
    said = lambda: open(os.path.join(p.data, 'run-entry.txt'), encoding='utf-8').read()
    h, _ = hidden([old, *p.args, '--quiet']); d = Door(p.door); first = d('times')['pid']
    d('cmd', cmd='start-with-windows', **{'with': True}); d('settings', change={'loud': {'target': -21}, 'pairs': {'001122334455': {'name': 'Mine alone'}}}); assert said().startswith(f'"{old}"'), said(); d.close(); time.sleep(0.5)
    eq(p.install('/S'), 0); eq(ended(h, 5), 0)
    d = Door(p.door); t = d('times'); assert t['pid'] != first; s = d('settings')['settings']; eq((s['loud']['target'], s['pairs']['001122334455']['name'], s['app']['start_with_windows']), (-21, 'Mine alone', True))
    end = time.time() + 5
    while not said().startswith(f'"{p.exe}"'): assert time.time() < end, said(); time.sleep(0.1)
    eq(d.until('views', lambda v: v['app']['starts_with_windows'])['app']['starts_with_windows'], True); d.close(); time.sleep(0.5)
    # The tried-out copy is still a file. Started again, it doesn't take the entry back.
    p2 = Door(p.door); p2('quit'); p2.close(); time.sleep(1.5); h, _ = hidden([old, *p.args, '--quiet']); d = Door(p.door); time.sleep(1); assert said().startswith(f'"{p.exe}"'), said(); d('quit'); d.close(); eq(ended(h, 12), 0)
    p.remove('/DELETEDATA'); gone(p.to); assert os.path.exists(old), 'only what the setup has put there is removed'

@test
def a_stuck_copy_does_not_block_the_setup():
    p = Place('stuck'); eq(p.install('/S'), 0)
    h, _ = hidden([p.exe, *p.args, '--quiet']); d = Door(p.door); time.sleep(0.5)
    d('hang'); d.close()
    t = time.time(); eq(p.install('/S'), 0); print(f'   {time.time() - t:.1f} s'); assert ended(h, 5) is not None
    d = Door(p.door); d('quit'); d.close(); time.sleep(1); p.remove('/DELETEDATA'); gone(p.to)

@test
def a_last_word_holds_nobody_up():
    """Somebody quits, and while the last sentence is still there to be read, they start the new setup, or remove the program."""
    p = Place('lastword'); eq(p.install('/S'), 0)
    def leaves(**why):
        h, _ = hidden([p.exe, *p.args, '--quiet']); d = Door(p.door); time.sleep(0.8); d('poke', **why)
        try: d('cmd', cmd='quit')
        except (OSError, RuntimeError): pass  # it can be gone before it has answered
        d.close()
        time.sleep(1.5); assert ended(h) is None, 'it ended without a word'; return h
    # The sentence stays for 12 s at most, and goes at once when somebody needs the file.
    h = leaves(what='hands-back 12'); t = time.time(); eq(runs([p.exe, *p.args, '--close']), 10); eq(ended(h, 1), 0); assert time.time() - t < 6, 'it waited for the last sentence'
    h = leaves(what='hands-back 12'); eq(p.install('/S'), 0); eq(ended(h), 0)
    # Neither does a voice program that still holds a slider. It would do so for far longer than a setup takes on the busiest PC.
    def quick(f, what): t = time.time(); f(); print(f'   {what} {time.time() - t:.1f} s'); assert time.time() - t < 60, 'it waited for the voice program'; eq(ended(h), 0)
    h = leaves(what='holds 120'); quick(lambda: eq(p.install('/S'), 0), 'setup')
    h = leaves(what='holds 120'); quick(lambda: (p.remove('/DELETEDATA'), gone(p.to)), 'removal'); no_entry()

class GitHub(http.server.BaseHTTPRequestHandler):
    files, asked = {}, []
    def do_GET(self):
        GitHub.asked.append((self.path, self.headers.get('User-Agent')))
        b = GitHub.files.get(self.path); self.send_response(200 if b is not None else 404); self.send_header('Content-Length', str(len(b or b''))); self.end_headers(); self.wfile.write(b or b'')
    def log_message(self, *a): pass

@test
def update():
    s = http.server.ThreadingHTTPServer(('127.0.0.1', 0), GitHub); threading.Thread(target=s.serve_forever, daemon=True).start()
    at = f'http://127.0.0.1:{s.server_port}/'; GitHub.asked.clear(); GitHub.files.clear()
    p = Place('update', f'--updates-from={at}'); eq(p.install('/S'), 0)
    exe = open(p.setup, 'rb').read(); S = 'Why-Is-This-So-Loud-setup.exe'
    def release(tag, sum_): GitHub.files.update({'/latest': json.dumps({'tag_name': tag, 'draft': False, 'prerelease': False, 'body': '- The fox jumps higher\r\n- Fewer bugs', 'assets': [{'name': n, 'browser_download_url': f'{at}{tag}/{n}'} for n in (S, 'SHA256SUMS.txt')]}).encode(), f'/{tag}/{S}': exe, f'/{tag}/SHA256SUMS.txt': f'{sum_}  {S}\n'.encode()})
    h, _ = hidden([p.exe, *p.args, '--quiet', '--pretend-version=0.9.0']); d = Door(p.door); news = lambda ok: d.until('views', lambda v: ok(v['app']['update']), 20)['app']['update']
    eq(d('views')['app']['version'], '0.9.0')
    # No release yet, then one that isn't newer, then a new one.
    d('cmd', cmd='look-for-update'); news(lambda u: u == 'Newest')
    release('v0.9.0', '0' * 64); d('cmd', cmd='look-for-update'); time.sleep(0.5); news(lambda u: u == 'Newest')
    release('v1.0.0', '0' * 64); d('cmd', cmd='look-for-update'); u = news(lambda u: 'There' in u); assert '1.0.0' in u and 'jumps higher' in u, u
    assert GitHub.asked[0][1].startswith('why-is-this-so-loud/'), GitHub.asked[0]
    # A setup that isn't what the release says is thrown away.
    d('cmd', cmd='install-update'); u = news(lambda u: 'Failed' in u); assert 'thrown away' in u, u; assert not os.path.exists(os.path.join(p.data, 'update')); eq(ended(h), None)
    # Yes, please. With the panel open.
    release('v1.0.0', hashlib.sha256(exe).hexdigest()); d('cmd', cmd='look-for-update'); news(lambda u: 'There' in u)
    d('cmd', cmd='panel'); d.until('windows', lambda w: 'panel' in w['windows'])
    t = time.time(); d('cmd', cmd='install-update'); d.close(); eq(ended(h, 40), 0)
    d = Door(p.door, 30); print(f'   from yes to the new version: {time.time() - t:.1f} s'); eq(d('views')['app']['version'], '1.0.0')
    d.until('windows', lambda w: 'panel' in w['windows']); has(d, 'Updated to version 1.0.0')
    gone(os.path.join(p.data, 'update'))  # the setup may still be closing, and then it goes a moment later
    d('quit'); d.close(); time.sleep(1)
    p.remove('/DELETEDATA'); gone(p.to); s.shutdown()

@test
def nothing_goes_online_when_switched_off():
    s = http.server.ThreadingHTTPServer(('127.0.0.1', 0), GitHub); threading.Thread(target=s.serve_forever, daemon=True).start(); GitHub.asked.clear(); GitHub.files.clear()
    f = ready(folder('offline'), app={'updates': False})
    with start(EXE, f, '--made-up=all', f'--updates-from=http://127.0.0.1:{s.server_port}/') as d:
        d('news', what='update'); time.sleep(1.0); eq(GitHub.asked, [])
        d('settings', change={'app': {'updates': True}}); d('news', what='update'); time.sleep(1.0); eq([a[0] for a in GitHub.asked], ['/latest'])
    s.shutdown()

def tidy():
    """Nothing of a test may stay on the PC, also when the test went wrong. Only what has the name of the tests."""
    e = entry()
    if e and os.path.exists(u := os.path.join(e['InstallLocation'], 'uninstall.exe')):
        print('   cleaning up after a test'); runs([u, '/S', '/DELETEDATA']); gone(u)
    if os.path.exists(LINK): os.remove(LINK)
    if entry() is not None: winreg.DeleteKey(winreg.HKEY_CURRENT_USER, KEY)
def tidily(t):
    def run():
        try: t()
        finally: tidy()
    run.__name__ = t.__name__; return run

if __name__ == '__main__':
    tidy(); e2e.main([tidily(t) for t in TESTS])
