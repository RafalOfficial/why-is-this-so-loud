# Makes the setup:   python installer/build.py EXE OUT.exe [NAME=… FOLDER=… ARGS=…]
# The three names are only for tests: another program name and folder, and the test switch for the app.
import os, re, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(HERE)
def languages(version):
    lines, now, all = [], None, {}
    for l in open(os.path.join(HERE, 'words.txt'), encoding='utf-8').read().split('\n'):
        if not l or l[0] == '#': continue
        name, sep, text = l.partition(' = ')
        if not sep: now = l.strip(); all[now] = {}; continue
        all[now][name] = text.replace('{V}', version).replace('$', '$$').replace('"', '$\\"')
    for lang, words in all.items():
        assert words.keys() == all['English'].keys(), (lang, words.keys() ^ all['English'].keys())
        lines.append(f'!insertmacro MUI_LANGUAGE "{lang}"')
        # The uninstaller has names of its own.
        for name, text in words.items(): lines.append(f'LangString {"un." if name in ("away", "forget", "remove") else ""}{name} ${{LANG_{lang.upper()}}} "{text}"')
    return '\n'.join(lines) + '\n'
def make(exe, out, **names):
    version = re.search(r'^version = "([\d.]+)"', open(os.path.join(ROOT, 'Cargo.toml'), encoding='utf-8').read(), re.M).group(1)
    tool = next(p for p in (os.environ.get('MAKENSIS'), os.path.expandvars(r'%LOCALAPPDATA%\tauri\NSIS\makensis.exe'), r'C:\Program Files (x86)\NSIS\makensis.exe') if p and os.path.exists(p))
    d = {'VERSION': version, 'SOURCE': os.path.abspath(exe), 'OUT': os.path.abspath(out), 'ICON': os.path.join(ROOT, 'assets', 'icon.ico'), 'LICENSE': os.path.join(ROOT, 'LICENSE'), **names}
    # All languages of the setup in one file, made from words.txt.
    words = os.path.join(os.path.dirname(os.path.abspath(out)), os.path.basename(out) + '.nsh')
    with open(words, 'w', encoding='utf-8-sig', newline='\r\n') as f: f.write(languages(version))
    d['WORDS'] = words
    r = subprocess.run([tool, '/V2', '/WX', '/INPUTCHARSET', 'UTF8', *(f'/D{k}={v}' for k, v in d.items()), os.path.join(HERE, 'setup.nsi')], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    os.remove(words)
    if r.returncode: sys.exit(r.stdout.decode('utf-8', 'replace'))
    return out
if __name__ == '__main__':
    if len(sys.argv) < 3: sys.exit(open(__file__, encoding='utf-8').read().split('import')[0])
    out = make(sys.argv[1], sys.argv[2], **dict(a.split('=', 1) for a in sys.argv[3:]))
    print(out, f'{os.path.getsize(out) / 1e6:.2f} MB')
