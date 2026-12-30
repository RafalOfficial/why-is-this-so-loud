# What the program costs while nothing happens: time until the icon is there, memory, processor time, also of the keeper.
#   python crates/app/tests/measure.py [seconds] [arguments for the app]      EXE and WORK as in e2e.py
import ctypes, sys, time
from e2e import *
class MEM(ctypes.Structure):
    _fields_ = [('cb', w.DWORD), ('faults', w.DWORD), *[(f'x{i}', ctypes.c_size_t) for i in range(9)], ('private_ws', ctypes.c_size_t), ('commit', ctypes.c_uint64)]
k.GetProcessTimes.argtypes = [w.HANDLE] + [ctypes.POINTER(ctypes.c_uint64)] * 4
k.K32GetProcessMemoryInfo.argtypes = [w.HANDLE, ctypes.c_void_p, w.DWORD]
k.QueryProcessCycleTime.argtypes = [w.HANDLE, ctypes.POINTER(ctypes.c_uint64)]
def look(pid):
    h = k.OpenProcess(0x1000, False, pid); m = MEM(); m.cb = ctypes.sizeof(m); t = [ctypes.c_uint64() for _ in range(4)]; c = ctypes.c_uint64()
    assert k.K32GetProcessMemoryInfo(h, ctypes.byref(m), m.cb), ctypes.get_last_error()
    k.GetProcessTimes(h, *map(ctypes.byref, t)); k.QueryProcessCycleTime(h, ctypes.byref(c)); k.CloseHandle(w.HANDLE(h))
    return m.private_ws / 2**20, m.x1 / 2**20, (t[2].value + t[3].value) / 1e7, c.value
if __name__ == '__main__':
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 30; more = [a for a in sys.argv[2:] if a != '--real-parts'] or ([] if '--real-parts' in sys.argv else ['--made-up=all'])
    f = ready(folder('measure')); b = bar()
    starts = []
    for i in range(5):
        with start(EXE, f, *more) as d:
            b.wait(); starts.append({n: round(ms) for n, ms in d.until('times', lambda t: any(n == 'parts' for n, _ in t['marks']))['marks']})
    print('starts (ms):', starts)
    with start(EXE, f, *more) as d:
        d.until('times', lambda t: t['keeper']); time.sleep(8)
        t = d('times')
        for name, pid in (('app', t['pid']), ('keeper', t['keeper'])):
            a = look(pid); x = time.perf_counter(); time.sleep(secs); z = look(pid); x = time.perf_counter() - x
            print(f'{name:7} private {z[0]:.1f} MB, with shared {z[1]:.1f} MB, {(z[2] - a[2]) / x * 100:.3f} % of a core over {x:.0f} s, {(z[3] - a[3]) / x / 1e6:.2f} million cycles a second')
        d('cmd', cmd='panel'); time.sleep(3); a = look(t['pid']); time.sleep(5); z = look(t['pid']); print(f'panel   private {z[0]:.1f} MB, {(z[2] - a[2]) / 5 * 100:.1f} % of a core while it is open'); d('cmd', cmd='panel'); time.sleep(4); z = look(t['pid']); print(f'after   private {z[0]:.1f} MB')
