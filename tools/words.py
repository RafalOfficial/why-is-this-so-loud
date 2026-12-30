# Texts a person reads: collects them from the code and compares them with the tables in assets/words.
#   python tools/words.py            what is missing or no longer used, per language
#   python tools/words.py list       every text, one per line, as `English text`
#   python tools/words.py ask FILE   numbered list for translators: `number|English|Polish`, the Polish shows what is meant
#   python tools/words.py take LANG LIST ANSWER   makes assets/words/LANG.txt from that list and lines `number|translation`
import glob, os, re, sys
root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
found = {}
for p in glob.glob(root + '/crates/*/src/**/*.rs', recursive=True):
    s = open(p, encoding='utf-8').read()
    s = re.split(r'\n#\[cfg\(test\)\]\s*\n(?:pub )?mod \w+ \{', s)[0]
    for m in re.finditer(r'\bt!\(\s*"((?:[^"\\]|\\.)*)"', s):
        t = re.sub(r'\\\n\s*', '', m[1]).replace('\\"', '"').replace("\\'", "'").replace('\\\\', '\\')
        found.setdefault(t, os.path.relpath(p, root).replace('\\', '/'))
texts = sorted(found, key=lambda t: (found[t], t))
# Whatever speaks of the fox has a second line for the pigeon, right below it: `English text ~ pigeon = ...`. Others may have one, too.
PIGEON = ' ~ pigeon'
speaks = lambda t: re.search(r'\bfox', t)
if sys.argv[1:] == ['list']:
    where = None
    for t in texts:
        if found[t] != where: where = found[t]; print('#', where)
        print(t)
    sys.exit()
def table_of(code):
    p = f'{root}/assets/words/{code}.txt'
    return dict(l.split(' = ', 1) for l in open(p, encoding='utf-8').read().split('\n') if l and l[0] != '#') if os.path.exists(p) else {}
if sys.argv[1:2] == ['ask']:
    pl = table_of('pl')
    with open(sys.argv[2], 'w', encoding='utf-8', newline='\n') as f:
        where = None
        for n, t in enumerate(texts, 1):
            if found[t] != where: where = found[t]; f.write(f'# {where}\n')
            f.write(f'{n}|{t}|{pl.get(t, "")}\n')
    sys.exit()
if sys.argv[1:2] == ['take']:
    code, asked, answer = sys.argv[2:5]; bad = 0
    english = dict(l.split('|')[:2] for l in open(asked, encoding='utf-8').read().split('\n') if l and l[0] != '#')
    said = table_of(code)
    for l in open(answer, encoding='utf-8').read().split('\n'):
        l = l.strip()
        if not l or l[0] == '#': continue
        n, _, t = l.partition('|'); t = t.strip()
        if n not in english: print('no such number:', l); bad = 1; continue
        e = english[n]
        if sorted(re.findall(r'\{\d*\}', e)) != sorted(re.findall(r'\{\d*\}', t)) and not re.search(r'\{\d\}', t): print(f'places differ: {n}|{e} -> {t}'); bad = 1; continue
        if not t: print('empty:', n); bad = 1; continue
        if '\u2014' in t or '\u2013' in t: print(f'a long dash: {n}|{t}'); bad = 1
        if len(t) > 1.6 * len(e) + 12: print(f'very long: {n}|{e} -> {t}')
        said[e] = t
    where = None
    with open(f'{root}/assets/words/{code}.txt', 'w', encoding='utf-8', newline='\n') as f:
        for t in texts:
            if t not in said: continue
            if found[t] != where: where = found[t]; f.write(f'# {where}\n')
            f.write(f'{t} = {said[t]}\n')
            if t + PIGEON in said: f.write(f'{t}{PIGEON} = {said[t + PIGEON]}\n')
    print(code, sum(t in said for t in texts), 'of', len(texts)); print('missing:', [n for n, e in english.items() if e not in said][:60]); sys.exit(bad)
print(len(texts), 'texts,', sum(map(len, texts)), 'letters')
bad = 0
for p in sorted(glob.glob(root + '/assets/words/*.txt')):
    table = {}
    for n, l in enumerate(open(p, encoding='utf-8').read().split('\n'), 1):
        if l and not l.startswith('#'):
            a, sep, b = l.partition(' = ')
            if not sep: print(f'{p}:{n}: no " = "'); bad = 1
            if sorted(re.findall(r'\{\d*\}', a)) != sorted(re.findall(r'\{\d*\}', b)) and not re.search(r'\{\d\}', b): print(f'{p}:{n}: places differ: {l}'); bad = 1
            table[a] = b
    missing = [t for t in texts if t not in table] + [t + PIGEON for t in texts if speaks(t) and t + PIGEON not in table]; old = [t for t in table if t.removesuffix(PIGEON) not in found]
    print(os.path.basename(p), len(table), 'texts,', len(missing), 'missing,', len(old), 'not used any more')
    if '-v' in sys.argv: [print('   missing:', t) for t in missing]; [print('   unused:', t) for t in old]
sys.exit(bad)
