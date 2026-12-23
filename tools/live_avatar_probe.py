# -*- coding: utf-8 -*-
"""实时读取运行中原神的当前操控角色 avatarId（与 native/src/avatar_mem.rs 同一链路）。

用法: python tools/live_avatar_probe.py [pid]
也可被其他脚本 import: read_avatar(pid) -> dict
"""
import ctypes
import ctypes.wintypes as wt
import struct
import sys

PROCESS_VM_READ = 0x0010
PROCESS_QUERY_INFORMATION = 0x0400
TH32CS_SNAPMODULE = 0x08

RVA_ROOT_SLOT = 0x56ED890
RVA_KLASS_SLOT = 0x5715090
OBJ_DICT_OFF = 0x170
OBJ_KEY_OFF = 0x230
VALUE_ID_OFF = 0x494

k32 = ctypes.WinDLL("kernel32", use_last_error=True)


class MODULEENTRY32W(ctypes.Structure):
    _fields_ = [
        ("dwSize", wt.DWORD),
        ("th32ModuleID", wt.DWORD),
        ("th32ProcessID", wt.DWORD),
        ("GlblcntUsage", wt.DWORD),
        ("ProccntUsage", wt.DWORD),
        ("modBaseAddr", ctypes.c_void_p),
        ("modBaseSize", wt.DWORD),
        ("hModule", wt.HMODULE),
        ("szModule", wt.WCHAR * 256),
        ("szExePath", wt.WCHAR * 260),
    ]


class Handle:
    def __init__(self, pid):
        self.h = k32.OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_INFORMATION, False, pid)
        if not self.h:
            raise OSError(ctypes.get_last_error(), "OpenProcess failed")

    def close(self):
        if self.h:
            k32.CloseHandle(self.h)
            self.h = 0

    def read(self, addr, n):
        buf = ctypes.create_string_buffer(n)
        got = ctypes.c_size_t(0)
        ok = k32.ReadProcessMemory(self.h, ctypes.c_void_p(addr), buf, n, ctypes.byref(got))
        if not ok or got.value != n:
            raise OSError("ReadProcessMemory failed @0x%X" % addr)
        return buf.raw

    def u32(self, addr):
        return struct.unpack("<I", self.read(addr, 4))[0]

    def u64(self, addr):
        return struct.unpack("<Q", self.read(addr, 8))[0]


def find_pid_and_module():
    """返回 (pid, base)。优先用参数给的 pid 由调用方处理。"""
    THERMO = None
    for pid in range(0, 0):
        pass
    raise NotImplementedError


def module_base(pid, exe_name="YuanShen.exe"):
    snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)
    if snap == -1 or snap == 0xFFFFFFFFFFFFFFFF:
        # TH32CS_SNAPMODULE can fail on 64-bit python due to handle sign; use c_void_p
        snap = k32.CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, pid)
    if snap in (0, -1, 0xFFFFFFFFFFFFFFFF):
        raise OSError(ctypes.get_last_error(), "CreateToolhelp32Snapshot failed")
    try:
        me = MODULEENTRY32W()
        me.dwSize = ctypes.sizeof(MODULEENTRY32W)
        if not k32.Module32FirstW(ctypes.c_void_p(snap), ctypes.byref(me)):
            raise OSError(ctypes.get_last_error(), "Module32FirstW failed")
        while True:
            if me.szModule.lower() == exe_name.lower():
                return me.modBaseAddr
            if not k32.Module32NextW(ctypes.c_void_p(snap), ctypes.byref(me)):
                break
        raise OSError("module %s not found" % exe_name)
    finally:
        k32.CloseHandle(ctypes.c_void_p(snap))


def read_avatar(pid):
    """返回 dict: {ok, id, key, base, reason, klass_ok}"""
    out = {"ok": False, "id": None, "key": None, "reason": ""}
    try:
        h = Handle(pid)
    except OSError as e:
        out["reason"] = "open: %s" % e
        return out
    try:
        base = module_base(pid)
        out["base"] = base
        p1 = h.u64(base + RVA_ROOT_SLOT)
        if not p1:
            out["reason"] = "p1 == 0"
            return out
        obj = h.u64(p1 + 0x5AD0)
        if not obj:
            out["reason"] = "obj == 0"
            return out
        key = h.u32(obj + OBJ_KEY_OFF)
        out["key"] = key
        d = h.u64(obj + OBJ_DICT_OFF)
        if not d:
            out["reason"] = "dict == 0"
            return out
        buckets = h.u64(d + 0x18)
        entries = h.u64(d + 0x20)
        comparer = h.u64(d + 0x28)
        out["dict"] = {"buckets": buckets, "entries": entries, "comparer": comparer}
        if not buckets or not entries or comparer:
            out["reason"] = "dict invalid (buckets=%x entries=%x comparer=%x)" % (buckets, entries, comparer)
            return out
        bc = h.u32(buckets + 0x18)
        ec = h.u32(entries + 0x18)
        out["counts"] = {"bucket_cnt": bc, "ent_cnt": ec}
        if not bc or not ec:
            out["reason"] = "count 0"
            return out
        hsh = key & 0x7FFFFFFF
        bi = hsh % bc
        first = h.u32(buckets + 0x20 + bi * 4)
        idx = struct.unpack("<i", struct.pack("<I", first))[0] - 1
        found = -1
        steps = 0
        while 0 <= idx < ec and steps < 64:
            steps += 1
            e = entries + 0x20 + idx * 24
            hh = h.u32(e)
            kk = h.u32(e + 8)
            if hh == hsh and kk == key:
                found = idx
                break
            idx = struct.unpack("<i", struct.pack("<I", h.u32(e + 4)))[0]
        out["chain_steps"] = steps
        if found < 0:
            out["reason"] = "key not found in dict (chain steps=%d)" % steps
            return out
        e = entries + 0x20 + found * 24
        val = h.u64(e + 0x10)
        if not val:
            out["reason"] = "value == 0"
            return out
        klass = h.u64(val)
        expected = h.u64(base + RVA_KLASS_SLOT)
        out["klass_ok"] = (klass == expected and expected != 0)
        out["klass"] = "0x%X" % klass
        out["expected_klass"] = "0x%X" % expected
        if not out["klass_ok"]:
            out["reason"] = "klass mismatch"
            return out
        aid = h.u32(val + VALUE_ID_OFF)
        out["id"] = aid
        out["ok"] = True
        return out
    except OSError as e:
        out["reason"] = str(e)
        return out
    finally:
        h.close()


if __name__ == "__main__":
    pid = int(sys.argv[1]) if len(sys.argv) > 1 else None
    if pid is None:
        import subprocess
        tl = subprocess.run(["tasklist", "/FI", "IMAGENAME eq YuanShen.exe", "/FO", "CSV", "/NH"], capture_output=True, text=True)
        line = tl.stdout.strip().splitlines()[0] if tl.stdout.strip() else ""
        parts = [p.strip('"') for p in line.split('","')]
        if len(parts) < 2:
            print("YuanShen.exe not running")
            sys.exit(1)
        pid = int(parts[1])
    r = read_avatar(pid)
    print("pid=%d result=%s" % (pid, r))