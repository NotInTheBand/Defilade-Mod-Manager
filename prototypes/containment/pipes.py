import ctypes, os, subprocess, sys
from ctypes import wintypes as w
k = ctypes.WinDLL("kernel32", use_last_error=True); a = ctypes.WinDLL("advapi32", use_last_error=True)
class SA(ctypes.Structure): _fields_ = [("n", w.DWORD), ("sd", ctypes.c_void_p), ("i", w.BOOL)]
k.CreateNamedPipeW.restype = ctypes.c_void_p
me = subprocess.run(["whoami", "/user", "/fo", "csv", "/nh"], capture_output=True, text=True).stdout.split('"')[3]
G = "S-1-9-5246700-1"
names = []
for i, d in enumerate([f"D:(A;;GA;;;SY)(A;;GA;;;OW)(A;;0x12019B;;;{G})", f"D:(A;;GA;;;SY)(A;;GA;;;{me})(A;;0x12019B;;;{G})", f"D:(A;;GA;;;SY)(A;;GA;;;{me})(A;;GA;;;{G})", f"D:(A;;GA;;;SY)(A;;GA;;;OW)(A;;GA;;;{G})"]):
    sd = ctypes.c_void_p(); assert a.ConvertStringSecurityDescriptorToSecurityDescriptorW(d, 1, ctypes.byref(sd), None)
    sa = SA(ctypes.sizeof(SA), sd, False); n = r"\\.\pipe\try-%d" % i
    for _ in range(8): h = k.CreateNamedPipeW(n, 3, 8, 8, 4096, 4096, 0, ctypes.byref(sa)); assert h != ctypes.c_void_p(-1).value, ctypes.get_last_error()
    print(i, d.replace(me, "ME")); names.append(n)
sys.stdout.flush()
env = dict(os.environ, SAME_OUTPUT="1")
for mode in ("medium", "tight"): print(mode, flush=True); subprocess.run([r"D:\fence.exe", mode, "20", r"D:\try.exe " + " ".join(names)], env=env)
