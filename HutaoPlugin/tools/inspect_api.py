# -*- coding: utf-8 -*-
"""Dump .NET metadata of Snap.Hutao.Remastered.dll for the plugin API surface.

Usage:
  python inspect_api.py                      # list all types in Snap.Hutao.Remastered.API
  python inspect_api.py <type-substr> ...    # dump matching types
"""
import sys
import dnfile

DLL = r"C:\Program Files\Snap.Hutao.Remastered\Snap.Hutao.Remastered.dll"

ET = {
    0x01: "void", 0x02: "bool", 0x03: "char", 0x04: "sbyte", 0x05: "byte",
    0x06: "short", 0x07: "ushort", 0x08: "int", 0x09: "uint", 0x0A: "long",
    0x0B: "ulong", 0x0C: "float", 0x0D: "double", 0x0E: "string",
    0x18: "intptr", 0x19: "uintptr", 0x1C: "object",
}

pe = dnfile.dnPE(DLL)
md = pe.net.mdtables
td_rows = list(md.TypeDef.rows)
tr_rows = list(md.TypeRef.rows)
ts_rows = list(md.TypeSpec.rows)
mr_rows = list(md.MemberRef.rows)
field_rows = list(md.Field.rows)
method_rows = list(md.MethodDef.rows)
param_rows = list(md.Param.rows)
prop_rows = list(md.Property.rows)
prop_map_rows = list(md.PropertyMap.rows)
gp_rows = list(md.GenericParam.rows)
ii_rows = list(md.InterfaceImpl.rows)


def td_full(t):
    ns = str(t.TypeNamespace or "")
    nm = str(t.TypeName or "")
    return (ns + "." + nm) if ns else nm


def blob_bytes(item):
    if item is None:
        return b""
    if hasattr(item, "value"):
        v = item.value
        if isinstance(v, (bytes, bytearray)):
            return bytes(v)
        try:
            return bytes(v)
        except Exception:
            pass
    if isinstance(item, (bytes, bytearray)):
        return bytes(item)
    try:
        return bytes(item)
    except Exception:
        return b""


def typedeforref(idx):
    tag = idx & 0x3
    rid = idx >> 2
    try:
        if tag == 0 and 1 <= rid <= len(td_rows):
            return td_full(td_rows[rid - 1])
        if tag == 1 and 1 <= rid <= len(tr_rows):
            r = tr_rows[rid - 1]
            ns = str(r.TypeNamespace or "")
            nm = str(r.TypeName or "")
            return (ns + "." + nm) if ns else nm
        if tag == 2 and 1 <= rid <= len(ts_rows):
            return "<typespec#%d>" % rid
    except Exception:
        pass
    return "<?%d>" % idx


def rowref(ci):
    """CodedIndex/table index -> printable name."""
    if ci is None:
        return None
    r = getattr(ci, "row", None)
    if r is None:
        return str(ci)
    if hasattr(r, "TypeName"):
        ns = str(getattr(r, "TypeNamespace", "") or "")
        nm = str(r.TypeName or "")
        return (ns + "." + nm) if ns else nm
    if hasattr(r, "Name"):
        return str(r.Name)
    return str(r)


class Reader:
    def __init__(self, data, pos=0):
        self.d = data
        self.p = pos

    def byte(self):
        b = self.d[self.p]
        self.p += 1
        return b

    def compressed(self):
        b = self.d[self.p]
        if b & 0x80 == 0:
            self.p += 1
            return b
        if b & 0xC0 == 0x80:
            v = ((b & 0x3F) << 8) | self.d[self.p + 1]
            self.p += 2
            return v
        v = ((b & 0x1F) << 24) | (self.d[self.p + 1] << 16) | (self.d[self.p + 2] << 8) | self.d[self.p + 3]
        self.p += 4
        return v


def parse_type(r: Reader, gparams=()):
    b = r.byte()
    if b == 0x45:  # pinned
        return parse_type(r, gparams)
    if b in (0x1F, 0x20):  # cmod
        r.compressed()
        return parse_type(r, gparams)
    if b == 0x01:
        return "void"
    if b in ET:
        if b in (0x0F, 0x10):
            pass
        return ET.get(b, "et%02x" % b)
    if b == 0x0F:
        return parse_type(r, gparams) + "*"
    if b == 0x10:
        return "ref " + parse_type(r, gparams)
    if b in (0x11, 0x12):
        idx = r.compressed()
        return typedeforref(idx)
    if b == 0x13:
        n = r.compressed()
        return gparams[n] if n < len(gparams) else "!%d" % n
    if b == 0x1E:
        n = r.compressed()
        return "!!%d" % n
    if b == 0x1D:
        return parse_type(r, gparams) + "[]"
    if b == 0x14:
        elem = parse_type(r, gparams)
        rank = r.compressed()
        nsz = r.compressed()
        for _ in range(nsz):
            r.compressed()
        nb = r.compressed()
        for _ in range(nb):
            r.compressed()
        return elem + "[" + "," * (rank - 1) + "]"
    if b == 0x15:
        base = r.byte()
        if base in (0x11, 0x12):
            idx = r.compressed()
            name = typedeforref(idx)
        else:
            name = "?"
        argc = r.compressed()
        args = [parse_type(r, gparams) for _ in range(argc)]
        return "%s<%s>" % (name, ", ".join(args))
    if b == 0x1B:
        r.byte()
        pc = r.compressed()
        parse_type(r, gparams)
        for _ in range(pc):
            parse_type(r, gparams)
        return "fnptr"
    if b in (0x16, 0x18, 0x19, 0x1C):
        return ET[b]
    return "et%02x" % b


def fmt_sig(blob, is_field=False, gparams=()):
    r = Reader(blob, 0)
    try:
        if is_field:
            r.byte()
            return parse_type(r, gparams)
        cc = r.byte()
        gen = cc & 0x0F
        if gen:
            r.compressed()
        pc = r.compressed()
        ret = parse_type(r, gparams)
        params = [parse_type(r, gparams) for _ in range(pc)]
        return "%s (%s)" % (ret, ", ".join(params))
    except Exception as e:
        return "<sigerr %s>" % e


def dump_type(idx, t):
    full = td_full(t)
    print("=" * 100)
    print("TYPE", full)
    ext = rowref(t.Extends)
    print("  extends:", ext)
    gparams = []
    for g in gp_rows:
        owner = getattr(g.Owner, "row_index", None)
        if owner == idx + 1:
            gparams.append((int(g.Number), str(g.Name)))
    gparams.sort()
    gpnames = [n for _, n in gparams]
    if gpnames:
        print("  generic params:", gpnames)
    for ii in ii_rows:
        if getattr(ii.Class, "row_index", None) == idx + 1:
            print("  implements:", rowref(ii.Interface))

    fields = [field_rows[f.row_index - 1] for f in (t.FieldList or [])]
    if fields:
        print("  -- fields --")
        for f in fields:
            try:
                fl = str(f.Flags)
                if "Literal" in fl or "Static" in fl:
                    pass
                print("    %-45s : %s" % (str(f.Name), fmt_sig(blob_bytes(f.Signature), True, gpnames)))
            except Exception as e:
                print("    ", f.Name, "ERR", e)

    methods = [method_rows[m.row_index - 1] for m in (t.MethodList or [])]
    if methods:
        print("  -- methods --")
        for m in methods:
            try:
                pnames = []
                for p in (m.ParamList or []):
                    pr = param_rows[p.row_index - 1]
                    if str(pr.Name):
                        pnames.append(str(pr.Name))
                print("    %-38s %s  [rva=0x%X] args=%s" % (str(m.Name), fmt_sig(blob_bytes(m.Signature), False, gpnames), int(m.Rva or 0), pnames))
            except Exception as e:
                print("    ", m.Name, "ERR", e)

    props = []
    for pm in prop_map_rows:
        if getattr(pm.Parent, "row_index", None) == idx + 1:
            props = [prop_rows[p.row_index - 1] for p in (pm.PropertyList or [])]
    if props:
        print("  -- properties --")
        for p in props:
            print("    prop %-40s : %s" % (str(p.Name), fmt_sig(blob_bytes(p.Type), True, gpnames)))

    # constants belonging to fields of this type
    try:
        field_ids = set(fi.row_index for fi in (t.FieldList or []))
        consts = []
        for c in md.Constant.rows:
            pr = getattr(c.Parent, "row_index", None)
            if pr in field_ids:
                consts.append((str(field_rows[pr - 1].Name), blob_bytes(c.Value)))
        if consts:
            print("  -- field constants --")
            for n, v in consts:
                print("    ", n, "=", v[:120])
    except Exception as e:
        pass


def main():
    args = sys.argv[1:]
    if not args:
        seen = []
        for t in td_rows:
            ns = str(t.TypeNamespace or "")
            if ns.startswith("Snap.Hutao.Remastered.API"):
                seen.append(td_full(t))
        for s in sorted(set(seen)):
            print(s)
        return
    for i, t in enumerate(td_rows):
        full = td_full(t)
        if any(a.lower() in full.lower() for a in args):
            dump_type(i, t)


if __name__ == "__main__":
    main()