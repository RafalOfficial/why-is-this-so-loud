# Runs the real program on an invisible desktop, with a folder of its own, and checks what it does.
#   python crates/app/tests/e2e.py [names of tests]      EXE = the program (built with --features lab), WORK = a folder for everything it writes
# Nothing here makes a sound, shows a window, connects anything or touches the settings of the person.
import json, os, shutil, sys, tempfile, time, traceback
HERE = os.path.dirname(os.path.abspath(__file__)); ROOT = os.path.dirname(os.path.dirname(os.path.dirname(HERE)))
sys.path[:0] = [HERE, os.path.join(ROOT, 'dev')]
from door import *
import taskbar as tb
EXE = os.environ.get('EXE', os.path.join(ROOT, 'targets', 'app', 'debug', 'why-is-this-so-loud.exe'))
WORK = os.environ.get('WORK', os.path.join(tempfile.gettempdir(), 'wits-e2e'))
TESTS = []
def test(f): TESTS.append(f); return f
def folder(name):
    p = os.path.join(WORK, name); shutil.rmtree(p, ignore_errors=True); os.makedirs(p); return p
def ready(folder_, **settings):
    """A folder of somebody who has been through the first run. In English, whatever Windows speaks: the tests read sentences."""
    app = {'language': 'en', **settings.pop('app', {})}
    json.dump({'set_up': True, 'app': app, **settings}, open(os.path.join(folder_, 'settings.json'), 'w')); return folder_
def app(folder_, *more, **kw): return start(EXE, folder_, *(more or ('--made-up=all',)), **kw)
def sent(d, clear=True): return d('sent', clear=clear)['sent']
def has(d, text, most=4.0):
    """Waits until something was sent or shown whose text contains this, and gives everything up to now back."""
    end, all = time.time() + most, []
    while True:
        all += sent(d)
        if any(text in s for s in all): return all
        if time.time() > end: raise AssertionError(f'"{text}" never came. There was: {all}')
        time.sleep(0.03)
def never(d, text, seconds=1.0):
    time.sleep(seconds); all = sent(d); assert not any(text in s for s in all), f'"{text}" in {all}'; return all
def eq(a, b): assert a == b, f'{a!r} instead of {b!r}'

BAR = None
def bar():
    global BAR
    if not BAR: BAR = tb.Taskbar()
    BAR.deaf = False; BAR.icons.clear(); BAR.calls.clear()
    return BAR

@test
def icon_comes_and_goes():
    b = bar()
    with app(ready(folder('icon'))) as d:
        b.wait(); i = b.one()
        d.until('views', lambda v: v['sound']['headsets'])
        eq((i['version'], i['size'], i['bpp'], i['showtip']), (4, (16, 16), 32, True))
        d.until('icon', lambda x: x['there'] and x['tip'] == 'Limit 72 dB'); time.sleep(0.3); eq(b.one()['tip'], 'Limit 72 dB')
        print('   icon after', [round(t) for n, t in d('times')['marks'] if n == 'icon'], 'ms')
        b.do(tb.LEFT); d.until('windows', lambda w: w['windows'] == ['panel'])
        # A double click arrives as two and only opens. A click after that shuts it.
        b.do(tb.LEFT); time.sleep(0.8); eq(d('windows')['windows'], ['panel'])
        b.do(tb.LEFT); d.until('windows', lambda w: w['windows'] == [])
        b.do(tb.MIDDLE); has(d, 'MuteOutput(true)'); d.until('icon', lambda x: x['tip'] == 'Muted')
        # The switch for the wheel stands for the turn and the click.
        d('settings', change={'look': {'icon_wheel': False}}); time.sleep(0.4); b.do(tb.MIDDLE); never(d, 'MuteOutput', 0.4)
        d('settings', change={'look': {'icon_wheel': True}}); b.do(tb.MIDDLE); has(d, 'MuteOutput(false)')
        # Somebody else was in front of the PC meanwhile: the volume part hears that it's this person's turn again.
        sent(d); d('news', what='front'); has(d, 'loud Settings')
        d('icon', did='up'); has(d, 'Step(1)')
    b.wait(0)
    eq(b.calls[-1], 'delete')

@test
def a_menu_stays_until_somebody_closes_it():
    b = bar(); shut = lambda: b.tell(0x1F)  # what Windows does to a menu when something else comes to the front
    def there(yes):
        end = time.time() + 2
        while b.menu() != yes: assert time.time() < end, f'the menu {"never came" if yes else "is still there"}'; time.sleep(0.005)
    f = ready(folder('menu'))
    with app(f) as d:
        b.wait(); b.do(tb.CONTEXT); there(True)
        # Shut right after it came, and nobody has touched anything: it opens again, and then it stays.
        for _ in range(3): shut(); time.sleep(0.15); there(True)
        time.sleep(1.2); assert b.menu()
        # Later that's right: somebody has gone on with another program.
        shut(); there(False); time.sleep(0.6); assert not b.menu(), 'it came back'
        # Esc counts at once.
        b.do(tb.CONTEXT); there(True); b.tell(0x100, 0x1B, 1); there(False); time.sleep(0.6); assert not b.menu(), 'it came back after Esc'
        # Something that never lets it stay wins in the end.
        b.do(tb.CONTEXT); there(True)
        for _ in range(5): shut(); time.sleep(0.15)
        assert not b.menu(); eq(sum('it opens again' in l for l in open(os.path.join(f, 'log.txt'), encoding='utf-8')), 7)
    # An open menu holds nobody up who wants us to end: right after it came, and later.
    for wait in (0, 1.5):
        with app(ready(folder('menu'))) as d: b.wait(); b.do(tb.CONTEXT); there(True); time.sleep(wait); d('quit'); d.close(); eq(ended(d.handle, 6), 0)

@test
def icon_survives_explorer():
    b = bar()
    with app(ready(folder('explorer'))) as d:
        window = next(iter(b.wait().icons))[0]
        b.down(); time.sleep(0.3)
        b.up(); b.created(window); b.wait(); eq(b.one()['version'], 4)
        # The new Explorer isn't listening yet: try again until it is.
        b.icons.clear(); b.deaf = True; b.created(window); d.until('icon', lambda x: not x['there'] and x['fails'] >= 1); time.sleep(0.5)
        b.deaf = False; b.wait(most=6); d.until('icon', lambda x: x['there'])
        # After sleep it's added again, and there is still only one.
        d('news', what='sleep'); d('news', what='wake'); time.sleep(0.3); eq(len(b.icons), 1)

@test
def icon_without_a_taskbar():
    b = bar(); b.deaf = True
    with app(ready(folder('late'))) as d:
        eq(d('icon')['there'], False); d('press', key='connect')
        d.until('views', lambda v: v['sound']['headsets'][0]['connected'])
        assert d('icon')['fails'] < 4, d('icon')
        b.deaf = False; b.wait()
        assert 'AirPods Pro' in b.one()['tip'], b.one()

@test
def two_copies_leave_each_other_alone():
    b = bar()
    with app(ready(folder('one'))) as x, app(ready(folder('two'))) as y:
        b.wait(2)
        x('cmd', cmd='hush'); x.until('views', lambda v: v['loud']['hush']); eq(y('views')['loud']['hush'], False)
        x('settings', change={'loud': {'target': -20}}); eq(y('settings')['settings']['loud']['target'], -24)
        time.sleep(0.8); eq(json.load(open(os.path.join(WORK, 'one', 'settings.json')))['loud']['target'], -20)
        # The same folder twice: the second one opens the panel of the first and ends.
        h, _ = hidden([EXE, '--lab-dir', os.path.join(WORK, 'one')]); eq(ended(h, 8), 0)
        x.until('windows', lambda w: w['windows'] == ['panel']); eq(y('windows')['windows'], [])
    b.wait(0)

@test
def settings_survive():
    f = folder('settings')
    open(os.path.join(f, 'settings.json'), 'w').write('{ damaged')
    with app(f) as d:
        # In the language of Windows, so only that something is said.
        assert d('views')['app']['settings_problem']; has(d, 'show Say')
        d('settings', change={'pods': {'pause': 'Never'}, 'set_up': True})
    s = json.load(open(os.path.join(f, 'settings.json'))); eq((s['pods']['pause'], s['set_up']), ('Never', True))
    assert os.path.exists(os.path.join(f, 'settings.broken.json'))
    with app(f) as d:
        eq((d('settings')['settings']['pods']['pause'], d('views')['app']['settings_problem']), ('Never', None))

@test
def damaged_settings_never_cost_the_rest():
    """The last good copy is in use, and nobody changes anything before the program is gone again. Then the next start has to find it, too."""
    f = folder('damaged'); good = {'set_up': True, 'loud': {'target': -19}, 'pairs': {'001122334455': {'name': 'Mine alone'}}}
    json.dump(good, open(os.path.join(f, 'settings.last.json'), 'w')); open(os.path.join(f, 'settings.json'), 'w').write('{ damaged')
    for n in range(3):
        with app(f) as d: s = d('settings')['settings']; eq((s['loud']['target'], s['pairs']['001122334455']['name'], s['set_up']), (-19, 'Mine alone', True)); time.sleep(0.3)
    # Something from a newer version: only that is lost, and also not before somebody changes something.
    json.dump({**good, 'look': {'theme': 'Sunset'}}, open(os.path.join(f, 'settings.json'), 'w'))
    for n in range(2):
        with app(f) as d: eq(d('settings')['settings']['loud']['target'], -19); assert d('views')['app']['settings_problem']
    assert 'Sunset' in open(os.path.join(f, 'settings.json')).read()

@test
def shortcuts():
    # Keys nobody has: F13 and up exist on no keyboard here.
    with app(ready(folder('keys'))) as d:
        # The window thread does it, and whatever is asked of it afterwards waits for that.
        def set_key(field, to): d('cmd', cmd='set-key', field=field, **{'with': to}); d('icon')
        set_key('hush', 'ctrl+alt+shift+f22'); eq(d('settings')['settings']['keys']['hush'], 'Ctrl+Alt+Shift+F22')
        set_key('connect', 'Ctrl+Alt+Shift+F22')
        p = d('views')['app']['key_problems']; assert p[0][0] == 'connect' and 'already use' in p[0][1], p
        eq(d('settings')['settings']['keys']['connect'], None)
        set_key('connect', 'Win+H'); assert 'Windows key' in d('views')['app']['key_problems'][0][1]
        with app(ready(folder('keys2'), keys={'hush': 'Ctrl+Alt+Shift+F22'})) as e:
            p = e.until('views', lambda v: v['app']['key_problems'])['app']['key_problems']; assert 'Another program' in p[0][1], p
            # Refused: the sentence stays, although the shortcuts were let go of just before.
            for on in (True, False): d('cmd', cmd='hold-keys', **{'with': on})
            set_key('hush', 'H'); time.sleep(0.5); p = d('views')['app']['key_problems']; assert [x for x in p if x[0] == 'hush'], p
            d('cmd', cmd='hold-keys', **{'with': True}); time.sleep(0.2)
            e('settings', change={'keys': {'panel': 'Ctrl+Alt+Shift+F21'}}); time.sleep(0.2); eq(e('views')['app']['key_problems'], [])

@test
def a_refused_shortcut_is_forgotten():
    with app(ready(folder('refused')), '--made-up=all', '--impatient') as d:
        why = lambda v: [p[1] for p in v['app']['key_problems']]
        d('cmd', cmd='set-key', field='hush', **{'with': 'H'}); d('icon'); v = d('views'); assert why(v), v['app']
        # The person has the answer. Nothing is wrong with the PC, so the checks say nothing about it.
        eq([c['health'] for c in v['app']['checks'] if c['what'] == 'Shortcuts'], ['Good'])
        d('settings', change={'app': {'language': 'pl'}}); w = d('views'); assert why(w) and why(w) != why(v), 'the sentence keeps its old language'
        d.until('views', lambda v: not why(v), 6)

@test
def a_last_word_after_quitting():
    f = ready(folder('lastword'))
    with app(f, door='wl-door-last') as d:
        time.sleep(0.8); d('poke', what='hands-back 12'); t = time.time(); d('cmd', cmd='quit'); d.close()
        time.sleep(1.5); assert ended(d.handle) is None, 'it ended without a word'
        # Whoever starts it again during these seconds gets a new one at once.
        h, pid = hidden([EXE, '--lab-dir', f, '--lab-door', 'wl-door-last', '--made-up=all', '--quiet']); e = Door('wl-door-last', 5); eq(e('times')['pid'], pid); assert ended(d.handle) is None, 'the last word was cut off'
        eq(ended(d.handle, 15), 0); print(f'   it was there for {time.time() - t:.1f} s'); assert 'a last word' in pids(f)
        # A script has nobody who reads it, and without a lower volume there is nothing to say.
        e('poke', what='hands-back 12'); eq(run(f, '--quit')[0], 0); t = time.time(); eq(ended(h, 12), 0); assert time.time() - t < 4; e.close()
    with app(f) as d: time.sleep(0.8); t = time.time(); d('cmd', cmd='quit'); d.close(); eq(ended(d.handle, 12), 0); assert time.time() - t < 4

@test
def somebody_stays_while_a_voice_program_holds_a_slider():
    f = ready(folder('held'))
    with app(f, door='wl-door-held') as d:
        time.sleep(0.5); d('poke', what='holds 5'); t = time.time(); d.close(); eq(run(f, '--quit')[0], 0); assert time.time() - t < 3, 'a script waits for the voice program'
        eq(ended(d.handle, 9), 0); assert 4.5 < time.time() - t < 9, time.time() - t; assert 'nobody has to stay any longer' in pids(f)
    # Started again meanwhile: the new one takes care of it, and the old one goes at once.
    with app(f, door='wl-door-held') as d:
        n = pids(f).count('still holds a slider'); time.sleep(0.5); d('poke', what='holds 60'); d('quit'); d.close(); end = time.time() + 12
        while pids(f).count('still holds a slider') == n: assert time.time() < end, 'it never came to that'; time.sleep(0.05)
        h, pid = hidden([EXE, '--lab-dir', f, '--lab-door', 'wl-door-held', '--made-up=all', '--quiet']); e = Door('wl-door-held', 5); eq(e('times')['pid'], pid); eq(ended(d.handle, 1.5), 0)
        e('quit'); e.close(); eq(ended(h, 8), 0)

@test
def a_moment_of_silence_isnt_muted():
    """The speakers are silent while the sound moves to the headphones. That's us, so nobody reads "Muted" anywhere."""
    with app(ready(folder('silence'))) as d:
        d('cmd', cmd='panel'); d.until('windows', lambda w: w['windows'] == ['panel'])
        says = lambda: (d('icon')['tip'].split('\n')[0], any('Muted' in (n['name'] + n['value']) for n in d('tree', window='panel')['tree']['widgets']))
        d.until('icon', lambda i: i['tip'].startswith('Limit')); d('poke', what='hush-speakers on'); time.sleep(0.4); eq(says(), ('Limit 72 dB', False)); assert d('views')['loud']['output']['muted'] is False
        d('poke', what='hush-speakers off'); time.sleep(0.3); eq(says(), ('Limit 72 dB', False)); assert not any('show Volume' in x for x in sent(d)), 'a volume bar, and nobody touched the volume'
        # Muted by the person before that: it stays theirs.
        d('icon', did='mute'); d.until('icon', lambda i: i['tip'].startswith('Muted')); d('poke', what='hush-speakers on'); time.sleep(0.4); eq(says(), ('Muted', True))

@test
def ends_with_windows():
    f = ready(folder('end'))
    with app(f, door='wl-door-end') as d:
        time.sleep(0.5); first = d('times')['pid']; d('settings', change={'loud': {'target': -30}})
        try: d('news', what='end')
        except RuntimeError: pass
        # It ends for real: something that has stopped working may not stand around.
        d.close(); eq(ended(d.handle, 12), 13); assert 'every slider is back' in pids(f), pids(f)
        eq(json.load(open(os.path.join(f, 'settings.json')))['loud']['target'], -30)
        # And then somebody says "Cancel". After half a minute, in a test 3 s, it's back, and that doesn't count as a crash.
        e = Door('wl-door-end', 25); assert e('times')['pid'] != first; assert 'the session goes on' in pids(f), pids(f)
        assert not os.path.exists(os.path.join(f, 'restarts.json')); e('quit'); e.close(); time.sleep(1.5)

@test
def a_script_that_asks_is_in_nobodys_way():
    f = ready(folder('script'))
    for i in range(4):
        # At sign-in both start in the same moment. The app used to wait for the script, and gave up.
        asks = [hidden([EXE, '--lab-dir', f, '--status'])[0] for _ in range(6)]
        with app(f, door='wl-door-script') as d: eq(d('windows')['windows'], [])
        for a in asks: assert ended(a, 15) in (0, 1)

def run(folder_, *words, most=10):
    """Our program on the command line: the code at the end, and what it printed."""
    import subprocess
    r = subprocess.run([EXE, '--lab-dir', folder_, *words], stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=most, creationflags=0x08000000)
    return r.returncode, r.stdout.decode()

@test
def command_line():
    f = ready(folder('line'))
    eq(run(f, '--status')[0], 1)
    assert 'Stream' not in run(f, '--help')[1] and '--loudness' in run(f, '--help')[1]
    with app(f) as d:
        d.until('views', lambda v: v['sound']['headsets'])
        eq(run(f, '--loudness', '65'), (0, '')); d.until('views', lambda v: v['loud']['output']['loudness'] == 65)
        eq(run(f, '--louder', '2')[0], 0); d.until('views', lambda v: v['loud']['output']['loudness'] == 69)
        code, text = run(f, '--status'); s = json.loads(text); eq((code, s['loudness'], s['headphones'][0]['connected']), (0, 69, False))
        eq(run(f, '--connect')[0], 0); d.until('views', lambda v: v['sound']['headsets'][0]['connected'])
        code, text = run(f, '--explode'); assert code == 2 and 'explode' in text, (code, text)
        t = time.time(); run(f, '--hush', 'on'); print(f'   a word takes {1000 * (time.time() - t):.0f} ms'); eq(d('views')['loud']['hush'], True)
        eq(run(f, '--quit')[0], 0); eq(ended(d.handle, 12), 0)

def pids(folder_):
    """Numbers of the copies that wrote into this log."""
    log = open(os.path.join(folder_, 'log.txt'), encoding='utf-8').read(); return log
@test
def killed_and_back_again():
    b = bar(); f = ready(folder('killed'))
    with app(f, '--made-up=pods,sound,media', door='wl-door-killed') as d:
        b.wait(); first = d('times')['pid']; time.sleep(1.0)
        kill(d.handle); eq(ended(d.handle, 5), 1); d.close()
        e = Door('wl-door-killed', 20); second = e('times')['pid']; assert second != first
        assert 'without a goodbye' in pids(f); eq(len(b.icons), 1 if len(b.icons) == 1 else 2)
        eq(e('windows')['windows'], [])
        # Ended a second time on purpose: it stays gone.
        import ctypes
        h = k.OpenProcess(0x1F0FFF, False, second); time.sleep(1.0); kill(h); eq(ended(h, 5), 1); e.close()
        time.sleep(4)
        try: Door('wl-door-killed', 1); raise AssertionError('it came back a second time')
        except RuntimeError: pass
        assert 'once too often' in pids(f)

@test
def a_keeper_that_was_ended_is_replaced():
    f = ready(folder('nobody'))
    with app(f, door='wl-door-nobody') as d:
        old = d.until('times', lambda t: t['keeper'])['keeper']; h = k.OpenProcess(0x1F0FFF, False, old); kill(h); eq(ended(h, 5), 1)
        new = d.until('times', lambda t: t['keeper'] != old, 10)['keeper']; time.sleep(0.5); pid = d('times')['pid']
        # And it does its work: the app is ended by force, and comes back.
        kill(d.handle); d.close(); e = Door('wl-door-nobody', 20); assert e('times')['pid'] != pid and new; assert 'things put back' in pids(f), pids(f); e('quit'); e.close(); time.sleep(1.5)

@test
def crashed_three_times():
    f = ready(folder('crashed'))
    with app(f, door='wl-door-crash') as d:
        for n in range(3):
            time.sleep(0.8)
            try: d('crash')
            except Exception: pass
            d.close(); d = Door('wl-door-crash', 25); print('   back again', n + 1)
        time.sleep(0.8)
        try: d('crash')
        except Exception: pass
        d.close(); time.sleep(4)
        try: Door('wl-door-crash', 1); raise AssertionError('it came back a fourth time')
        except RuntimeError: pass

@test
def goodbye_means_goodbye():
    f = ready(folder('goodbye'))
    with app(f) as d: time.sleep(1.0)
    time.sleep(1.5); log = pids(f)
    assert 'goodbye' in log and 'without a goodbye' not in log, log

@test
def a_part_that_hangs_at_the_end():
    f = ready(folder('unfinished'))
    with app(f, door='wl-door-unfinished') as d:
        time.sleep(1.0); d('hang', part='sound'); t = time.time(); d('quit'); d.close(); eq(ended(d.handle, 12), 12); assert time.time() - t < 6
    # The keeper cleans up, and nobody starts it again: the person wanted it to end.
    end = time.time() + 5
    while 'things put back' not in pids(f): assert time.time() < end, pids(f)[-600:]; time.sleep(0.1)
    time.sleep(2); log = pids(f); assert 'the rest is for the keeper' in log and log.count(' starts on Windows') == 1, log[-800:]
    try: Door('wl-door-unfinished', 1); raise AssertionError('it came back')
    except RuntimeError: pass
    # The person quits, and ends what is left of it in the Task Manager. That's no reason to come back either.
    f = ready(folder('leftover'))
    with app(f, door='wl-door-leftover') as d:
        time.sleep(1.0); d('hang', part='sound'); d('quit'); d.close(); time.sleep(1.0); kill(d.handle); eq(ended(d.handle, 5), 1)
    time.sleep(4); log = pids(f); assert 'things put back' in log and log.count(' starts on Windows') == 1, log[-800:]

@test
def notes_wait_for_a_good_moment():
    f = ready(folder('moment')); shows = lambda s: [x for x in s if x.startswith('show')]
    with app(f) as d:
        d.until('views', lambda v: v['sound']['headsets']); time.sleep(0.3); sent(d)
        d('poke', what='case-open'); has(d, 'show Case'); d.until('windows', lambda w: 'card' in w['windows'])
        d('moment', **{'is': 'full'}); d('poke', what='connected'); time.sleep(11); sent(d)
        d('poke', what='low'); d('poke', what='case-open'); eq(shows(never(d, 'show', 1.5)), [])
        d('press', key='card'); has(d, 'show Case')
        d('moment', **{'is': 'calm'}); time.sleep(10); sent(d); d('poke', what='case-open'); has(d, 'show C')

@test
def quit_and_start_again_at_once():
    f = ready(folder('again'))
    with app(f, door='wl-door-again') as d:
        d('quit'); d.close()
        h, pid = hidden([EXE, '--lab-dir', f, '--lab-door', 'wl-door-again', '--made-up=all', '--quiet'])
        eq(ended(d.handle, 12), 0); e = Door('wl-door-again', 12); eq(e('times')['pid'], pid); e('quit'); e.close(); eq(ended(h, 12), 0)

@test
def starting_a_stuck_one_again_repairs_it():
    f = ready(folder('stuck'))
    with app(f, door='wl-door-stuck') as d:
        time.sleep(0.8); d('hang'); d.close()
        t = time.time(); h, pid = hidden([EXE, '--lab-dir', f, '--lab-door', 'wl-door-stuck'], 0x20)
        assert ended(d.handle, 40) is not None; e = Door('wl-door-stuck', 15); eq(e('times')['pid'], pid); print(f'   a new one after {time.time() - t:.1f} s')
        e('quit'); e.close(); eq(ended(h, 15), 0)

@test
def a_wild_thread_is_noticed():
    f = ready(folder('wild'))
    with app(f, '--made-up=all', '--impatient', door='wl-door-wild') as d:
        first = d('times')['pid']; time.sleep(3); d('burn', seconds=60); d.close()
        # The whole program starts anew, and says who it was. (A new door means a new copy.)
        end = time.time() + 40
        while 'starting anew' not in pids(f): assert time.time() < end, pids(f)[-600:]; time.sleep(0.2)
        eq(ended(d.handle, 15), 0); e = Door('wl-door-wild', 15); assert e('times')['pid'] != first; assert 'burner' in pids(f), pids(f)[-800:]
        assert 'without a goodbye' not in pids(f); e('quit'); e.close(); time.sleep(1)

@test
def first_start_by_hand():
    f = folder('first')
    with app(f, open=True) as d:
        d.until('windows', lambda w: w['windows'] == ['first-run'])
    f = ready(folder('hand'))
    with app(f, open=True) as d:
        d.until('windows', lambda w: w['windows'] == ['panel'])

@test
def the_plank_follows_the_hand():
    with app(ready(folder('hand2'))) as d:
        d('cmd', cmd='panel'); d.until('windows', lambda w: w['windows'] == ['panel']); time.sleep(0.8)
        x, y, wide, high = next(n for n in d('tree', window='panel')['tree']['widgets'] if n['id'] == 'loudness')['rect']; x += wide * 0.9; y += high / 2  # the sign at the end. In the middle lies the fox
        now = lambda: d('views')['loud']['output']['loudness']; mouse = lambda does, y: d('mouse', window='panel', does=does, x=x, y=y)
        before = now(); mouse('move', y); mouse('down', y)
        for i in range(1, 11): mouse('move', y + i * 4); time.sleep(0.03)
        time.sleep(0.2); held = now(); assert held < before - 5, (before, held)
        mouse('up', y + 40); d('mouse', window='panel', does='away'); time.sleep(0.4); eq(now(), held)

@test
def louder_in_vain_gets_an_answer():
    """The loudness is a limit at the ear. Turning Windows up there changes nothing, and a note says why. Our own steps take the limit along."""
    with app(ready(folder('limit'))) as d:
        bars = lambda: [c for c in sent(d) if 'show Volume' in c]; d.until('views', lambda v: v['loud']['output']['limit'] == 72)
        d('poke', what='windows-volume 0.7'); time.sleep(0.4); b = bars(); assert len(b) == 1 and 'loudness: 72.0, part: 0.7' in b[0] and 'ceiling: true' in b[0], b
        d('poke', what='windows-volume 0.6'); time.sleep(0.4); eq(bars(), [])
        d('press', key='louder'); time.sleep(0.3); b = bars(); assert len(b) == 1 and 'loudness: 74.0' in b[0] and 'ceiling: false' in b[0], b
        d('cmd', cmd='loudness', **{'with': 85}); time.sleep(0.2); sent(d); d('press', key='louder'); time.sleep(0.8); b = bars(); assert len(b) == 1 and 'loudness: 85.0' in b[0] and 'ceiling: true' in b[0], b

@test
def a_rest_says_that_the_volume_went_down():
    with app(ready(folder('rest'))) as d:
        said = lambda: [n['name'] for n in d('tree', window='note')['tree']['widgets'] if 'went down with me' in n['name'] + n['value']]
        d('poke', what='hands-back 14'); sent(d); d('cmd', cmd='rest', **{'with': 60}); x = has(d, 'show Say'); eq(sum('show' in c for c in x), 1)
        d.until('windows', lambda w: 'note' in w['windows']); assert said(), d('tree', window='note'); d('cmd', cmd='resume'); time.sleep(0.3)
        # Nothing went down, so there is nothing to say.
        d('poke', what='hands-back 0'); sent(d); d('cmd', cmd='rest', **{'with': 60}); never(d, 'show Say')

@test
def he_is_on_the_screen_or_in_the_panel_and_never_in_both():
    f = ready(folder('out'), look={'floating_fox': True, 'move_anyway': True, 'fox_numbers': True}); there = lambda *w: d.until('windows', lambda x: x['windows'] == sorted(w), 4)
    with app(f) as d:
        there('fox'); t = d('tree', window='fox')['tree']; ids = {x['id']: x for x in t['widgets']}
        assert ids['fox']['role'] == 'Button' and '72 dB' in ids['fox']['value'], ids['fox']
        if 'limit' not in ids:  # `ANYWHERE` is held back
            print('   he only stands on the taskbar in this build'); d('click', window='fox', id='fox'); d.until('windows', lambda w: 'panel' in w['windows'], 4); return
        assert 'max 72 dB' in ids['fox']['value'], ids['fox']; eq(ids['limit']['role'], 'Slider')
        # A click opens the panel, and he goes home into it. However that closes, he is back.
        for how in ('icon', 'key', 'icon'):
            d('click', window='fox', id='fox'); there('panel'); time.sleep(0.6)
            if how == 'icon': d('icon', did='open')
            else: d('key', window='panel', key='Esc')
            there('fox'); time.sleep(0.6)
        # One decibel at a time, from the number he shows.
        sent(d); d('click', window='fox', id='quieter'); has(d, 'Loudness(71'); d.until('views', lambda v: round(v['loud']['output']['loudness']) == 71)
        time.sleep(0.4); d('click', window='fox', id='louder'); has(d, 'Loudness(72')
        # A game fills the screen, and is over.
        d('moment', **{'is': 'full'}); there(); d('moment', **{'is': 'free'}); there('fox')
        d('settings', change={'look': {'floating_fox': False}}); there(); d('settings', change={'look': {'taskbar_battery': True}}); d('cmd', cmd='connect')
        d.until('windows', lambda x: x['windows'] == ['fox'], 12)  # the note about the connection goes by itself
        assert 'limit' not in [x['id'] for x in d('tree', window='fox')['tree']['widgets']], 'only the numbers of the battery'
        d('settings', change={'look': {'floating_fox': True}}); d.until('windows', lambda w: w['windows'] == ['fox']); time.sleep(0.5)
        assert 'limit' in [x['id'] for x in d('tree', window='fox')['tree']['widgets']]
        # Start over: he goes, with everything else that was set.
        d('cmd', cmd='reset-settings'); there('first-run')

@test
def an_old_setup_is_thrown_away_as_soon_as_nothing_holds_it():
    f = ready(folder('oldsetup')); u = os.path.join(f, 'update'); os.makedirs(u); exe = os.path.join(u, 'Why-Is-This-So-Loud-setup.exe'); open(exe, 'wb').write(b'x' * 1000)
    with open(exe, 'rb') as held, app(f) as d:  # nobody can delete a file that is open like this, and neither one that runs
        time.sleep(1.5); assert os.path.exists(exe); held.close(); end = time.time() + 5
        while os.path.exists(u): assert time.time() < end, 'it stays there'; time.sleep(0.05)

@test
def files():
    f = ready(folder('files')); out = lambda n: os.path.join(f, n)
    def pick(d, cmd, name, **more): d('file', path=out(name)); d('cmd', cmd=cmd, **more); has(d, 'show Say')
    with app(f) as d:
        d('settings', change={'loud': {'target': -19}, 'pairs': {'001122334455': {'name': 'Mine alone'}}}); sent(d)
        pick(d, 'save-settings', 'mine.json'); eq(json.load(open(out('mine.json'), encoding='utf-8'))['loud']['target'], -19)
        # Start over: the first run comes again, right away and alone, also out of a rest.
        d('cmd', cmd='settings', **{'with': 'About'}); d('cmd', cmd='hush', **{'with': True}); d('cmd', cmd='rest'); d.until('views', lambda v: v['app']['rest_until']); sent(d)
        d('cmd', cmd='reset-settings'); d.until('windows', lambda w: w['windows'] == ['first-run']); time.sleep(0.4); x = sent(d); s = d('settings')['settings']; loud = [c for c in x if c.startswith('loud ')]
        eq(loud[:3], ['loud Hush(false)', 'loud ClearCaught', 'loud ForgetAll']); assert 'loud Resume' in loud and not any('show' in c for c in x), x; assert not d('views')['app']['rest_until']
        eq((s['loud']['target'], s['set_up'], s['pairs']['001122334455']['name']), (-24, False, 'Mine alone')); eq(d('windows')['windows'], ['first-run'])
        # The limits aren't in such a file, and "Start over" has forgotten them. So one still has to be picked, and the first run stays.
        pick(d, 'load-settings', 'mine.json'); s = d('settings')['settings']; eq((s['loud']['target'], s['set_up']), (-19, False)); assert 'first-run' in d('windows')['windows']
        # Whoever has picked one keeps it when they load a file.
        d('settings', change={'set_up': True}); pick(d, 'load-settings', 'mine.json'); s = d('settings')['settings']; eq((s['loud']['target'], s['set_up']), (-19, True))
        # Cut off in the middle: nothing changes. One strange value costs only itself.
        open(out('bad.json'), 'w').write(open(out('mine.json'), encoding='utf-8').read()[:400]); pick(d, 'load-settings', 'bad.json'); eq(d('settings')['settings']['loud']['target'], -19)
        open(out('odd.json'), 'w').write('{"loud": {"target": "x", "guard": false}, "pods": {}}'); pick(d, 'load-settings', 'odd.json'); s = d('settings')['settings']; eq((s['loud']['target'], s['loud']['guard'], s['set_up']), (-24, False, True))
        pick(d, 'load-settings', 'mine.json')
        pick(d, 'save-report', 'report.txt'); r = open(out('report.txt'), encoding='utf-8-sig').read()
        assert 'CHECKS' in r and 'SETTINGS' in r and 'LOG' in r, r[:500]
        for name in ('Mine alone', '001122334455', 'Spotify', 'Fortnite', os.environ['USERNAME'], os.environ['COMPUTERNAME']): assert name.lower() not in r.lower(), f'{name} is in the report'
        # A picture for the pair, then another one, and "Back to the drawing". The dialog comes every time, and copies nobody needs go.
        d('icon', to=out('any.png')); of = lambda s: s['settings']['pairs']['001122334455']['picture']
        def picked(before):
            d('file', path=out('any.png')); d('cmd', cmd='pick-picture', address=0x001122334455)
            p = of(d.until('settings', lambda s: of(s) and of(s) != before)); assert os.path.exists(p), p; return p
        def gone(p):
            end = time.time() + 5
            while os.path.exists(p): assert time.time() < end, f'{p} is still there'; time.sleep(0.05)
        p = picked(None); q = picked(p); gone(p); assert os.path.exists(q), q
        d('settings', change={'pairs': {'001122334455': {'picture': None}}}); gone(q); assert os.path.exists(out('any.png'))

@test
def checks_page():
    f = ready(folder('checks'))
    with app(f) as d:
        c = {x['what']: x for x in d('views')['app']['checks']}
        eq((c['Your limit']['health'], c['Bluetooth']['health'], c['Start with Windows']['health'], c['Start with Windows']['fix']), ('Good', 'Good', 'Hint', 'Switch on'))
        d('cmd', cmd='start-with-windows', **{'with': True}); v = d('views')['app']; eq(v['starts_with_windows'], True)
        entry = open(os.path.join(f, 'run-entry.txt')).read(); assert entry.endswith('" --quiet') and '.exe' in entry, entry
        d('cmd', cmd='start-with-windows', **{'with': False}); eq(d('views')['app']['starts_with_windows'], False)
        d('cmd', cmd='rest', **{'with': 10}); c = d.until('views', lambda v: v['app']['rest_until'])['app']['checks'][0]; eq((c['health'], c['fix']), ('Hint', 'Wake him up'))

@test
def ears_to_players():
    """The way from an event to a player, through the whole program."""
    f = ready(folder('ears'))
    with app(f) as d:
        d('poke', what='connected'); d('poke', what='in both'); has(d, 'WePlay'); sent(d)
        t = time.time(); d('poke', what='out left'); has(d, 'Pause('); print(f'   bud out to pause: {1000 * (time.time() - t):.0f} ms, door included')
        d.until('views', lambda v: not v['media']['players'][0]['playing'])
        d('poke', what='in left'); has(d, 'Resume'); d.until('views', lambda v: v['media']['players'][0]['playing'])
        d('news', what='lock'); never(d, 'Pause('); d('news', what='unlock'); has(d, 'WakeUp')
        d('cmd', cmd='toggle'); s = has(d, 'Disconnect('); assert [x for x in s if 'Pause(' in x or 'Disconnect(' in x][0].startswith('media Pause'), s

def main(tests):
    want = sys.argv[1:]; bad = []
    for t in [t for t in tests if not want or t.__name__ in want]:
        began = time.time()
        try: t(); print(f'ok    {t.__name__} ({time.time() - began:.1f} s)', flush=True)
        except Exception: bad.append(t.__name__); print(f'WRONG {t.__name__}', flush=True); traceback.print_exc()
    print(f'{len(bad)} wrong: {bad}' if bad else 'all right'); sys.exit(bool(bad))
if __name__ == '__main__': main(TESTS)
