# -*- coding: utf-8 -*-
"""Batch search IL of types matching a substring for a regex.

Usage: python grep_il.py <type-substr> <regex> [--all-methods]
Prints matching lines with METHOD context. Loads the 25MB assembly once.
"""
import sys
import re
import dnfile
from dncil.cil.body import CilMethodBody
from dncil.cil.body.reader import CilMethodBodyReaderBase

DLL = r"C:\Program Files\Snap.Hutao.Remastered\Snap.Hutao.Remastered.dll"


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
        self.offset = rva
        return self.offset


def main():
    tsub = sys.argv[1].lower()
    rx = re.compile(sys.argv[2], re.I)
    pe = dnfile.dnPE(DLL)
    md = pe.net.mdtables
    td_rows = list(md.TypeDef.rows)
    method_rows = list(md.MethodDef.rows)
    field_rows = list(md.Field.rows)
    mr_rows = list(md.MemberRef.rows)
    tr_rows = list(md.TypeRef.rows)
    # nested class map: nested row_index -> enclosing row_index
    enclosing = {}
    try:
        for nc in md.NestedClass.rows:
            enclosing[nc.NestedClass.row_index] = nc.EnclosingClass.row_index
    except Exception:
        pass
    name_cache = {}

    def full_name(rid):
        if rid in name_cache:
            return name_cache[rid]
        t = td_rows[rid - 1]
        ns = str(t.TypeNamespace or '')
        nm = str(t.TypeName or '')
        if rid in enclosing:
            fn = full_name(enclosing[rid]) + '+' + nm
        else:
            fn = (ns + '.' + nm) if ns else nm
        name_cache[rid] = fn
        return fn

    td_map = {}
    for i in range(len(td_rows)):
        td_map[i + 1] = full_name(i + 1)

    def tok_name(v):
        table = (v >> 24) & 0xFF
        rid = v & 0xFFFFFF
        try:
            if table == 0x70:
                us = pe.net.user_strings.get(rid)
                return 'str"%s"' % getattr(us, "value", us)
            if table == 0x06 and 1 <= rid <= len(method_rows):
                return "method " + str(method_rows[rid - 1].Name)
            if table == 0x0A and 1 <= rid <= len(mr_rows):
                r = mr_rows[rid - 1]
                cn = ""
                try:
                    cr = getattr(r.Class, "row", None)
                    if cr is not None:
                        cn = str(getattr(cr, "TypeName", "") or getattr(cr, "Name", ""))
                except Exception:
                    pass
                return "%s::%s" % (cn, r.Name)
            if table == 0x04 and 1 <= rid <= len(field_rows):
                return "field " + str(field_rows[rid - 1].Name)
            if table == 0x01 and 1 <= rid <= len(tr_rows):
                return "typeref " + str(tr_rows[rid - 1].TypeName)
            if table == 0x02 and 1 <= rid <= len(td_rows):
                return "type " + td_map.get(rid, "?")
            if table == 0x2B:
                ms = md.MethodSpec.rows[rid - 1]
                inner = getattr(ms, "Method", None)
                r = getattr(inner, "row", None)
                nm = str(getattr(r, "Name", "")) if r is not None else ""
                return "methodspec " + (nm or "?")
        except Exception as e:
            return "tokerr %s" % e
        return "tok_0x%08X" % v

    def disasm(m):
        rva = int(m.Rva or 0)
        if rva == 0:
            return None
        try:
            body = CilMethodBody(DnfileReader(pe, rva))
        except Exception as e:
            return [("ERR", str(e))]
        out = []
        for insn in body.instructions:
            op = insn.opcode.name
            operand = insn.operand
            if operand is None:
                out.append((op, ""))
            elif hasattr(operand, "table") and hasattr(operand, "rid"):
                tv = (int(operand.table) << 24) | int(operand.rid)
                out.append((op, tok_name(tv)))
            elif hasattr(operand, "value") and type(operand).__name__ == "Token":
                out.append((op, tok_name(int(operand.value))))
            else:
                out.append((op, repr(operand)))
        return out

    for ti, t in enumerate(td_rows):
        full = td_map[ti + 1]
        if tsub not in full.lower():
            continue
        for mi in (t.MethodList or []):
            m = method_rows[mi.row_index - 1]
            ins = disasm(m)
            if ins is None:
                continue
            hits = [(op, od) for op, od in ins if rx.search(op) or rx.search(od or "")]
            if hits:
                print("== %s :: %s (rva=0x%X)" % (full, m.Name, int(m.Rva)))
                for op, od in ins:
                    print("    %-14s %s" % (op, od))


if __name__ == "__main__":
    main()