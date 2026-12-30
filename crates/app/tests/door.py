# Talks to a test copy of the app through its test door (started with --lab-dir … --lab-door NAME).
#   python door.py NAME windows
#   python door.py NAME click window=panel id=hush
#   python door.py NAME '{"do":"settings","change":{"pods":{"pause":"Never"}}}'
# In a test:  from door import Door, start;  with start(exe, folder) as d: d("views")["loud"]["hush"]
import contextlib, ctypes, json, os, sys, time
from ctypes import wintypes as w
u, k = ctypes.WinDLL('user32', use_last_error=True), ctypes.WinDLL('kernel32', use_last_error=True)
u.CreateDesktopW.restype = k.OpenProcess.restype = w.HANDLE
u.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p]
k.WaitForSingleObject.argtypes = [w.HANDLE, w.DWORD]
k.TerminateProcess.argtypes = [w.HANDLE, w.UINT]
k.GetExitCodeProcess.argtypes = [w.HANDLE, ctypes.POINTER(w.DWORD)]

class Refused(Exception): pass

class Door:
    def __init__(self, name, wait=15.0):
        self.name, end = name, time.time() + wait
        while True:
            try:
                self.f = open(rf'\\.\pipe\{name}', 'r+b', buffering=0); return
            except OSError as e:
                if time.time() > end: raise RuntimeError(f'no test door "{name}": {e}')
                time.sleep(0.02)
    def __call__(self, do, **more):
        self.f.write((json.dumps({'do': do, **more}) + '\n').encode())
        got = b''
        while not got.endswith(b'\n'):
            try: part = self.f.read(65536)
            except OSError: part = b''
            if not part and 'quit' in (do, more.get('cmd')): return {}  # it can be gone before it has answered
            if not part: raise RuntimeError(f'the app is gone while it should "{do}"')
            got += part
        a = json.loads(got)
        if not a.pop('ok'): raise Refused(f'{do} {more}: {a.get("error")}')
        return a
    def until(self, what, ok, most=5.0):
        """Asks again and again until ok(answer) is true, and gives the answer back."""
        end = time.time() + most
        while True:
            a = self(what)
            if ok(a): return a
            if time.time() > end: raise AssertionError(f'{what} never became right within {most} s: {json.dumps(a)[:1500]}')
            time.sleep(0.03)
    def close(self): self.f.close()

class SI(ctypes.Structure):
    _fields_ = [('cb', w.DWORD), ('r', w.LPWSTR), ('desk', w.LPWSTR), ('title', w.LPWSTR), ('x', w.DWORD), ('y', w.DWORD), ('xs', w.DWORD), ('ys', w.DWORD), ('xc', w.DWORD), ('yc', w.DWORD), ('fill', w.DWORD), ('flags', w.DWORD), ('show', w.WORD), ('cbr', w.WORD), ('lpr', ctypes.c_void_p), ('i', w.HANDLE), ('o', w.HANDLE), ('e', w.HANDLE)]
class PI(ctypes.Structure):
    _fields_ = [('p', w.HANDLE), ('t', w.HANDLE), ('pid', w.DWORD), ('tid', w.DWORD)]

class LIMITS(ctypes.Structure):
    _fields_ = [('a', ctypes.c_int64 * 2), ('flags', w.DWORD), ('b', ctypes.c_size_t * 2), ('c', w.DWORD), ('d', ctypes.c_size_t), ('e', w.DWORD * 2), ('io', ctypes.c_uint64 * 6), ('m', ctypes.c_size_t * 4)]
k.CreateJobObjectW.restype = w.HANDLE
k.SetInformationJobObject.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p, w.DWORD]
k.AssignProcessToJobObject.argtypes = [w.HANDLE, w.HANDLE]
k.ResumeThread.argtypes = [w.HANDLE]
job = None
def together(process):
    """Everything a test starts ends with the test, however the test ends."""
    global job
    if not job:
        job = k.CreateJobObjectW(None, None); l = LIMITS(); l.flags = 0x2000
        assert k.SetInformationJobObject(job, 9, ctypes.byref(l), ctypes.sizeof(l)), ctypes.get_last_error()
    assert k.AssignProcessToJobObject(job, process), ctypes.get_last_error()

DESK = 'wl-test'
def hidden(args, prio=0x20):
    """Starts a program on a desktop nobody sees. Returns (handle, pid)."""
    global desk
    desk = u.CreateDesktopW(DESK, None, None, 0, 0x10000000, None)
    assert desk, ctypes.get_last_error()
    si, pi = SI(), PI()
    si.cb, si.desk = ctypes.sizeof(SI), DESK
    import subprocess
    assert k.CreateProcessW(None, ctypes.create_unicode_buffer(args if isinstance(args, str) else subprocess.list2cmdline(args)), None, None, False, prio | 4, None, None, ctypes.byref(si), ctypes.byref(pi)), ctypes.get_last_error()
    together(pi.p); k.ResumeThread(w.HANDLE(pi.t)); k.CloseHandle(w.HANDLE(pi.t))
    return pi.p, pi.pid
def ended(handle, most=0.0):
    """The exit code, or None while it runs."""
    if k.WaitForSingleObject(handle, int(most * 1000)): return None
    c = w.DWORD(); k.GetExitCodeProcess(handle, ctypes.byref(c)); return c.value
def kill(handle, code=1): k.TerminateProcess(handle, code)

@contextlib.contextmanager
def start(exe, folder, *more, door=None, prio=0x20, open=False):
    """A test copy of the app with its own folder. It's asked to end afterwards, and ended by force only when it doesn't.
    open = as if somebody had double-clicked it: the panel or the first run opens."""
    os.makedirs(folder, exist_ok=True)
    name = door or f'wl-door-{os.getpid()}-{abs(hash(folder)) % 100000}'
    h, pid = hidden([exe, '--lab-dir', folder, '--lab-door', name, *([] if open else ['--quiet']), *more], prio)
    d = None
    try:
        d = Door(name); d.handle, d.pid = h, pid
        yield d
    finally:
        if ended(h) is None:
            try: (d if d and not d.f.closed else Door(name, 2))('quit')
            except Exception as e: print('  quit:', e)
            if ended(h, 12) is None: print('  had to be ended by force'); kill(h)
        if d: d.close()

if __name__ == '__main__':
    if len(sys.argv) < 3: sys.exit(__doc__ or open(__file__).read().split('import')[0])
    d = Door(sys.argv[1], 2)
    if sys.argv[2].startswith('{'):
        v = json.loads(sys.argv[2]); a = d(v.pop('do'), **v)
    else:
        def value(t):
            try: return json.loads(t)
            except ValueError: return t
        a = d(sys.argv[2], **{x.split('=', 1)[0]: value(x.split('=', 1)[1]) for x in sys.argv[3:]})
    print(json.dumps(a, indent=1, ensure_ascii=False))
