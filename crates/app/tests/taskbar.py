# A pretend taskbar for the invisible desktop. The real one only lives on the desktop of the person, so without this nobody could test
# the icon by the clock. It takes what `Shell_NotifyIcon` sends, answers where the icon is, and clicks on it.
import ctypes, sys, threading, time
from ctypes import wintypes as w
u, g, k = ctypes.WinDLL('user32', use_last_error=True), ctypes.WinDLL('gdi32'), ctypes.WinDLL('kernel32')
LRESULT = ctypes.c_ssize_t
PROC = ctypes.WINFUNCTYPE(LRESULT, w.HWND, w.UINT, w.WPARAM, w.LPARAM)
u.DefWindowProcW.restype = u.SendMessageW.restype = LRESULT
u.DefWindowProcW.argtypes = u.SendMessageW.argtypes = u.PostMessageW.argtypes = [w.HWND, w.UINT, w.WPARAM, w.LPARAM]
u.OpenDesktopW.restype = u.CreateDesktopW.restype = w.HANDLE
u.CreateDesktopW.argtypes = [w.LPCWSTR, w.LPCWSTR, ctypes.c_void_p, w.DWORD, w.DWORD, ctypes.c_void_p]
u.SetThreadDesktop.argtypes = [w.HANDLE]
u.CreateWindowExW.restype = w.HWND
u.CreateWindowExW.argtypes = [w.DWORD, w.LPCWSTR, w.LPCWSTR, w.DWORD, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_int, w.HWND, w.HMENU, w.HINSTANCE, w.LPVOID]
u.GetIconInfo.argtypes = [w.HICON, ctypes.c_void_p]
g.GetObjectW.argtypes = [w.HANDLE, ctypes.c_int, ctypes.c_void_p]
g.DeleteObject.argtypes = [w.HANDLE]
EACH = ctypes.WINFUNCTYPE(w.BOOL, w.HWND, w.LPARAM)
u.EnumDesktopWindows.argtypes = [w.HANDLE, EACH, w.LPARAM]
u.GetClassNameW.argtypes = [w.HWND, w.LPWSTR, ctypes.c_int]
u.IsWindowVisible.argtypes = [w.HWND]
class WC(ctypes.Structure):
    _fields_ = [('style', w.UINT), ('proc', PROC), ('a', ctypes.c_int), ('b', ctypes.c_int), ('inst', w.HINSTANCE), ('icon', w.HICON), ('cur', w.HANDLE), ('br', w.HBRUSH), ('menu', w.LPCWSTR), ('name', w.LPCWSTR)]
class CDS(ctypes.Structure):
    _fields_ = [('what', ctypes.c_size_t), ('n', w.DWORD), ('p', ctypes.c_void_p)]
class NID(ctypes.Structure):  # as it travels: handles have 32 bits, also from a 64-bit program
    _pack_ = 1
    _fields_ = [('size', w.DWORD), ('hwnd', w.DWORD), ('id', w.UINT), ('flags', w.UINT), ('msg', w.UINT), ('icon', w.DWORD), ('tip', w.WCHAR * 128), ('state', w.DWORD), ('mask', w.DWORD), ('info', w.WCHAR * 256), ('version', w.UINT), ('title', w.WCHAR * 64), ('iflags', w.DWORD), ('guid', ctypes.c_byte * 16), ('balloon', w.DWORD)]
class ICONINFO(ctypes.Structure): _fields_ = [('f', w.BOOL), ('x', w.DWORD), ('y', w.DWORD), ('mask', w.HBITMAP), ('colour', w.HBITMAP)]
class BITMAP(ctypes.Structure): _fields_ = [('t', w.LONG), ('w', w.LONG), ('h', w.LONG), ('wb', w.LONG), ('p', w.WORD), ('bpp', w.WORD), ('bits', ctypes.c_void_p)]

LEFT, KEY, CONTEXT, MOVE, MIDDLE = 0x400, 0x401, 0x7B, 0x200, 0x208
class Taskbar:
    """icons: (window, id) -> what it looks like. deaf = it's there but takes no icons, like Explorer in the first seconds."""
    RECT = (1000, 700, 1024, 724)
    def __init__(self, desk='wl-test'):
        self.desk, self.icons, self.calls, self.deaf = desk, {}, [], False
        self.proc = PROC(self.hear)  # once and for good: the window class keeps it
        self.up()
    def up(self):
        self.ready = threading.Event()
        self.t = threading.Thread(target=self.run, daemon=True); self.t.start()
        assert self.ready.wait(5) and self.h, 'no window for the pretend taskbar'
    def run(self):
        self.d = d = u.CreateDesktopW(self.desk, None, None, 0, 0x10000000, None)
        self.h = None
        if u.SetThreadDesktop(d):
            c = WC(proc=self.proc, name='Shell_TrayWnd', inst=k.GetModuleHandleW(None))
            u.RegisterClassW(ctypes.byref(c))
            self.h = u.CreateWindowExW(0, 'Shell_TrayWnd', None, 0x80000000, 0, 690, 1200, 40, None, None, c.inst, None)
        self.ready.set()
        m = w.MSG()
        while self.h and u.GetMessageW(ctypes.byref(m), None, 0, 0) > 0: u.DispatchMessageW(ctypes.byref(m))
    def hear(self, h, m, wp, lp):
        if m == 0x4A:
            c = CDS.from_address(lp)
            if c.what == 1: return self.notify(c)
            if c.what == 3:  # where is it?  1 = left and top, 2 = right and bottom
                a = (w.DWORD * 8).from_address(c.p)
                x, y = self.RECT[:2] if a[1] == 1 else self.RECT[2:]
                return x | y << 16
        if m == 0x10: u.DestroyWindow(h); return 0
        if m == 2: u.PostQuitMessage(0); return 0
        return u.DefWindowProcW(h, m, wp, lp)
    def notify(self, c):
        what = w.DWORD.from_address(c.p + 4).value
        n = NID(); ctypes.memmove(ctypes.byref(n), c.p + 8, min(ctypes.sizeof(n), c.n - 8))
        key = (n.hwnd, n.id)
        if self.deaf: return 0
        self.calls.append(['add', 'modify', 'delete', 'focus', 'version'][what])
        if what == 0 and key in self.icons or what in (1, 2, 4) and key not in self.icons: return 0
        if what == 2: del self.icons[key]; return 1
        i = self.icons.setdefault(key, {'version': 0})
        if what == 4: i['version'] = n.version; return 1
        if n.flags & 1: i['msg'] = n.msg
        if n.flags & 2: i['size'], i['bpp'] = self.look(n.icon)
        if n.flags & 4: i['tip'] = n.tip
        i['showtip'] = bool(n.flags & 128)
        return 1
    def look(self, icon):
        i, b = ICONINFO(), BITMAP()
        if not u.GetIconInfo(icon, ctypes.byref(i)): return None, None
        g.GetObjectW(i.colour, ctypes.sizeof(b), ctypes.byref(b)); g.DeleteObject(i.colour); g.DeleteObject(i.mask)
        return (b.w, b.h), b.bpp
    def one(self):
        assert len(self.icons) == 1, self.icons
        return next(iter(self.icons.values()))
    def wait(self, n=1, most=8):
        end = time.time() + most
        # An icon comes first and says a moment later what it understands.
        while len(self.icons) != n or any(i['version'] == 0 for i in list(self.icons.values())):
            assert time.time() < end, f'{self.icons} instead of {n} icons'
            time.sleep(0.02)
        return self
    def do(self, what, x=1010, y=710):
        (h, i), v = next(iter(self.icons.items()))
        assert v['version'] == 4, v
        u.PostMessageW(h, v['msg'], y << 16 | x, i << 16 | what)
    def tell(self, m, a=0, b=0):
        """Any message for the window behind the icon."""
        u.PostMessageW(next(iter(self.icons))[0], m, a, b)
    def menu(self):
        """Is a menu open? It has a window of Windows' own class."""
        found = []
        def one(h, _):
            b = ctypes.create_unicode_buffer(20); u.GetClassNameW(h, b, 20)
            if b.value == '#32768' and u.IsWindowVisible(h): found.append(h)
            return True
        u.EnumDesktopWindows(self.d, EACH(one), 0); return bool(found)
    def down(self):
        """Explorer has crashed."""
        self.icons.clear(); u.PostMessageW(self.h, 0x10, 0, 0); self.t.join(5)
    def created(self, window):
        """What a new Explorer sends to every window."""
        u.PostMessageW(window, u.RegisterWindowMessageW('TaskbarCreated'), 0, 0)
