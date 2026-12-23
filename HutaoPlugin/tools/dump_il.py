# -*- coding: utf-8 -*-
"""Dump IL of methods in Snap.Hutao.Remastered.dll (dnfile + dncil).

Usage:
  python dump_il.py <type-substr> [method-substr]
  python dump_il.py --types <substr>      # only list matching types
"""
import sys
import dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase

DLL = r"C:\Program Files\Snap.Hutao.Remastered\Snap.Hutao.Remastered.dll"
pe = dnfile.dnPE(DLL)
md = pe.net.mdtables
td_rows = list(md.TypeDef.rows)
method_rows = list(md.MethodDef.rows)
field_rows = list(md.Field.rows)
mr_rows = list(md.MemberRef.rows)
tr_rows = list(md.TypeRef.rows)
ts_rows = list(md.TypeSpec.rows)
ms_rows = list(md.MethodSpec.rows)
param_rows = list(md.Param.rows)


def td_full(t):
    ns = str(t.TypeNamespace or "")
    nm = str(t.TypeName or "")
    return (ns + "." + nm) if ns else nm


def tok_name(tok):
    try:
        v = tok.value if hasattr(tok, "value") else int(tok)
    except Exception:
        return str(tok)
    table = (v >> 24) & 0xFF
    rid = v & 0xFFFFFF
    try:
        if table == 0x70:
            us = pe.net.user_strings.get(rid)
            s = getattr(us, "value", us)
            return 'str"%s"' % s
        if table == 0x06 and 1 <= rid <= len(method_rows):
            m = method_rows[rid - 1]
            return "method " + str(m.Name)
        if table == 0x0A and 1 <= rid <= len(mr_rows):
            r = mr_rows[rid - 1]
            cls = r.Class
            cn = ""
            try:
                if hasattr(cls, "row") and cls.row is not None:
                    cn = getattr(cls.row, "TypeName", "") or getattr(cls.row, "Name", "")
            except Exception:
                pass
            return "%s::%s" % (cn, r.Name)
        if table == 0x04 and 1 <= rid <= len(field_rows):
            return "field " + str(field_rows[rid - 1].Name)
        if table == 0x01 and 1 <= rid <= len(tr_rows):
            return "typeref " + str(tr_rows[rid - 1].TypeName)
        if table == 0x02 and 1 <= rid <= len(td_rows):
            return "type " + td_full(td_rows[rid - 1])
        if table == 0x2B and 1 <= rid <= len(ms_rows):
            ms = ms_rows[rid - 1]
            inner = getattr(ms, "Method", None)
            nm = ""
            try:
                r = getattr(inner, "row", None)
                if r is not None:
                    nm = str(getattr(r, "Name", ""))
            except Exception:
                pass
            if not nm:
                nm = tok_name(getattr(inner, "value", inner))
            return "methodspec " + nm
    except Exception as e:
        return "tok?%s" % e
    return "tok_0x%08X" % v


class DnfileReader(CilMethodBodyReaderBase):
    def __init__(self, pe, rva):
        self.pe = pe
        self.rva = rva
        self.offset = 0

    def read(self, n):
        data = self.pe.get_data(self.rva + self.offset, n)
        if data is None:
            return b""
        if isinstance(data, str):
            return data.encode("latin1")
        self.offset += len(data)
        return bytes(data)

    def tell(self):
        return self.offset

    def seek(self, rva):
        # dncil passes offsets relative to the start of the method body
        self.offset = rva
        return self.offset


def dump_method(m):
    rva = int(m.Rva or 0)
    print("-" * 90)
    print("METHOD", str(m.Name), "rva=0x%X" % rva)
    if rva == 0:
        print("   (no body)")
        return
    try:
        body = CilMethodBody(DnfileReader(pe, rva))
    except Exception as e:
        print("   parse err:", e)
        return
    for insn in body.instructions:
        op = insn.opcode.name
        operand = insn.operand
        if operand is None:
            print("   %04X: %s" % (insn.offset, op))
        elif hasattr(operand, "value") and type(operand).__name__ == "Token":
            print("   %04X: %-12s %s" % (insn.offset, op, tok_name(operand)))
        elif hasattr(operand, "table") and hasattr(operand, "rid"):
            tv = (int(operand.table) << 24) | int(operand.rid)
            print("   %04X: %-12s %s   # 0x%08X" % (insn.offset, op, tok_name(tv), tv))
        else:
            print("   %04X: %-12s %r" % (insn.offset, op, operand))


def main():
    args = sys.argv[1:]
    if not args:
        print(__doc__)
        return
    if args[0] == "--types":
        sub = args[1].lower() if len(args) > 1 else ""
        for t in td_rows:
            full = td_full(t)
            if sub in full.lower():
                print(full)
        return
    tsub = args[0].lower()
    msub = args[1].lower() if len(args) > 1 else None
    for t in td_rows:
        full = td_full(t)
        if tsub not in full.lower():
            continue
        for mi in (t.MethodList or []):
            m = method_rows[mi.row_index - 1]
            if msub and msub not in str(m.Name).lower():
                continue
            dump_method(m)


if __name__ == "__main__":
    main()