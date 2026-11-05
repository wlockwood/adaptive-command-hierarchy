"""Export original BAR strategic PNG icons without executing Lua or editing art.

Only source tables and audited icon postprocessing are interpreted. Missing or
unresolved unit icon names have asset=null; an absent referenced PNG is an error.
"""
import argparse
import ast
import base64
import copy
import hashlib
import itertools
import json
import math
from pathlib import Path, PurePosixPath
import re
import struct
import zlib

ICON_POSTPROCESS = '''
local ORDER_STRUCTURE, ORDER_GROUND, ORDER_AIR, ORDER_COMMANDER = 0, 1, 2, 3
local function isTrue(v)
 return v == true or v == 1 or v == "true" or v == "1"
end
local function unitDrawOrder(def)
 local cp = def.customparams or {}
 if isTrue(def.canfly) then
  return ORDER_AIR
 elseif isTrue(cp.iscommander) or isTrue(cp.isdecoycommander) or isTrue(cp.isscavcommander) or isTrue(cp.isscavdecoycommander) then
  return ORDER_COMMANDER
 elseif (tonumber(def.speed) or 0) == 0 then
  return ORDER_STRUCTURE
 end
 return ORDER_GROUND
end
for _, file in ipairs(VFS.DirList("units/", "*.lua", nil, true)) do
 local success, defs = pcall(VFS.Include, file)
 if success and type(defs) == "table" then
  for unitName, def in pairs(defs) do
   local icontype = icontypes[unitName]
   if icontype and type(def) == "table" and icontype.drawOrder == nil then
    icontype.drawOrder = unitDrawOrder(def)
   end
  end
 end
end
local newIcontypes = {}
for name, params in pairs(icontypes) do
 newIcontypes[name] = params
 newIcontypes[name .. "_scav"] = { size = params.size or 1, drawOrder = params.drawOrder }
 if params.bitmap then
  newIcontypes[name .. "_scav"].bitmap = params.bitmap:gsub("/", "/inverted/")
 end
end
return newIcontypes
'''

class Unknown:
    def __deepcopy__(self, memo):
        return self


UNKNOWN = Unknown()


def tokens(text):
    result, pos = [], 0
    while pos < len(text):
        if text[pos].isspace(): pos += 1; continue
        comment = text.startswith("--", pos)
        begin = pos + 2 if comment else pos
        long = re.match(r"\[(=*)\[", text[begin:])
        if long:
            close = "]" + long[1] + "]"
            end = text.find(close, begin + len(long[0]))
            if end < 0: raise ValueError("unterminated Lua long string/comment")
            if not comment: result.append(("string", text[begin + len(long[0]):end].removeprefix("\n")))
            pos = end + len(close); continue
        if comment:
            end = text.find("\n", pos); pos = len(text) if end < 0 else end; continue
        if text[pos] in "\"'":
            start, quote = pos, text[pos]; pos += 1
            while pos < len(text):
                if text[pos] == "\\": pos += 2
                elif text[pos] == quote: pos += 1; break
                else: pos += 1
            else: raise ValueError("unterminated Lua string")
            # Source paths/keys use the common quoted-string escape subset.
            result.append(("string", ast.literal_eval(text[start:pos]))); continue
        match = re.match(r"(?:0[xX][0-9a-fA-F]+|(?:\d+\.?(?!\.)\d*|\.\d+)(?:[eE][-+]?\d+)?)", text[pos:])
        if match:
            raw = match[0]; result.append(("number", float(int(raw, 16)) if raw.lower().startswith("0x") else float(raw)))
            pos += len(raw); continue
        match = re.match(r"[A-Za-z_][A-Za-z_0-9]*", text[pos:])
        if match: result.append(("name", match[0])); pos += len(match[0]); continue
        symbol = ".." if text.startswith("..", pos) else text[pos]
        result.append(("symbol", symbol)); pos += len(symbol)
    return result


def literal(expression):
    if len(expression) == 1:
        kind, value = expression[0]
        if kind in ("number", "string"): return value
        if kind == "name" and value in ("true", "false", "nil"):
            return {"true": True, "false": False, "nil": None}[value]
    if expression and all(k == "number" or v in ("+", "-", "*", "/", "(", ")") for k, v in expression):
        tree = ast.parse(" ".join(str(v) for _, v in expression), mode="eval")
        def number(node):
            if isinstance(node, ast.Constant) and type(node.value) in (int, float): return node.value
            if isinstance(node, ast.UnaryOp) and isinstance(node.op, (ast.USub, ast.UAdd)):
                return -number(node.operand) if isinstance(node.op, ast.USub) else number(node.operand)
            if isinstance(node, ast.BinOp) and isinstance(node.op, (ast.Add, ast.Sub, ast.Mult, ast.Div)):
                a, b = number(node.left), number(node.right)
                return {ast.Add: lambda: a+b, ast.Sub: lambda: a-b, ast.Mult: lambda: a*b, ast.Div: lambda: a/b}[type(node.op)]()
            raise ValueError("unsupported numeric expression")
        value = number(tree.body)
        if not math.isfinite(value): raise ValueError("nonfinite source number")
        return value
    return UNKNOWN


def table(stream, start):
    if stream[start][1] != "{": raise ValueError("expected Lua table")
    result, index, auto = {}, start + 1, 1
    while index < len(stream):
        if stream[index][1] == "}": return result, index + 1
        if stream[index][1] in (",", ";"): index += 1; continue
        if stream[index][0] == "name" and stream[index+1][1] == "=":
            key = stream[index][1].lower(); index += 2
        elif stream[index][1] == "[":
            end = index+1
            while stream[end][1] != "]": end += 1
            key = literal(stream[index+1:end]); index = end+2
            if key is UNKNOWN: raise ValueError("dynamic key inside data table")
        else: key = auto; auto += 1
        if stream[index][1] == "{": value, index = table(stream, index)
        else:
            begin, depth = index, 0
            while index < len(stream):
                symbol = stream[index][1]
                if depth == 0 and symbol in (",", ";", "}"): break
                if symbol in ("(", "[", "{"): depth += 1
                elif symbol in (")", "]", "}"): depth -= 1
                index += 1
            value = literal(stream[begin:index])
        result[key.lower() if isinstance(key, str) else key] = value
    raise ValueError("unterminated Lua data table")


def concat(expression, env):
    parts = []
    for kind, value in expression:
        if value == "..": continue
        if kind == "string": parts.append(value)
        elif kind == "number": parts.append(str(int(value)))
        elif kind == "name" and value in env: parts.append(str(env[value]))
        else: raise ValueError("unsupported generated unit expression")
    return "".join(parts)


def metadata(definition, source):
    override = definition.get("icontype")
    if override is UNKNOWN or (override is not None and override is not False and not isinstance(override, str)):
        raise ValueError("dynamic/non-string unit icontype in " + source)
    cp = definition.get("customparams", {})
    return dict(override=override, speed=definition.get("speed", 0), canfly=definition.get("canfly", False),
                flags={k: cp.get(k, False) for k in ("iscommander", "isdecoycommander", "isscavcommander", "isscavdecoycommander")} if isinstance(cp, dict) else {}, source=source)


def read_units(root, source_files):
    units, pending, generated, unsupported = {}, [], set(), []
    def read(path):
        relative = path.relative_to(root).as_posix()
        raw = path.read_bytes(); source_files[relative] = hashlib.sha256(raw).hexdigest()
        return tokens(raw.decode("utf-8-sig"))
    for path in sorted((root / "units").rglob("*.lua")):
        stream = read(path); relative = path.relative_to(root).as_posix()
        direct = next((i+1 for i in range(len(stream)-1) if stream[i][1] == "return" and stream[i+1][1] == "{"), None)
        if direct is not None:
            definitions, _ = table(stream, direct)
            for name, definition in definitions.items():
                if not isinstance(name,str): raise ValueError("invalid unit definition key " + relative)
                if not isinstance(definition,dict):
                    aliases=[]
                    for at in range(direct-10):
                        if ([v for _,v in stream[at:at+7]]==["local","def","=","VFS",".","Include","("]
                                and stream[at+7][0]=="string" and stream[at+9][1]=="."):
                            safe_source(root,stream[at+7][1]);aliases.append(stream[at+10][1])
                    if len(aliases)!=1: raise ValueError("invalid unit definition table " + relative)
                    flags=None
                    for at in range(direct-4):
                        if [v for _,v in stream[at:at+4]]==["def",".","customparams","="] and stream[at+4][1]=="{":
                            custom,_=table(stream,at+4);flags=metadata({"customparams":custom},relative)["flags"]
                    pending.append((name,aliases[0],relative,{"flags":flags} if flags is not None else {}));generated.add(name)
                    continue
                if name in units: raise ValueError("duplicate unit source " + name)
                units[name] = metadata(definition, relative)
            continue
        local_tables, providers, domains = {}, {}, {}
        for i in range(len(stream)-3):
            if stream[i][1] == "local" and stream[i+2][1] == "=":
                if stream[i+3][1] == "{": local_tables[stream[i+1][1]], _ = table(stream, i+3)
                elif [v for _,v in stream[i+3:i+7]] == ["VFS", ".", "Include", "("] and stream[i+7][0] == "string":
                    providers[stream[i+1][1]] = stream[i+7][1]
            if stream[i][1] == "for" and stream[i+2][1] == "=" and stream[i+3][0] == "number":
                low, high = int(stream[i+3][1]), int(stream[i+5][1])
                if high-low > 128 or high < low: raise ValueError("unbounded generated unit loop")
                domains[stream[i+1][1]] = list(range(low, high+1))
        # Source boss generators first populate a keyed parameter table from a
        # literal list. Propagate only finite table keys; never execute values.
        for _ in range(2):
            for i in range(len(stream)-8):
                if stream[i][1] == "for" and stream[i+2][1] == "in" and stream[i+3][1] == "pairs":
                    domains[stream[i+1][1]] = list(local_tables.get(stream[i+5][1], {}))
                elif stream[i][1] == "for" and stream[i+4][1] == "in" and stream[i+5][1] == "pairs":
                    values=local_tables.get(stream[i+7][1], {})
                    domains[stream[i+1][1]] = list(values)
                    domains[stream[i+3][1]] = list(values.values())
                if (stream[i][1] in local_tables and stream[i+1][1]=="[" and stream[i+2][1] in domains
                        and [v for _,v in stream[i+3:i+7]]==["]","=","{","}"]):
                    for key in domains[stream[i+2][1]]:
                        if isinstance(key,(str,int,float)): local_tables[stream[i][1]][key]={}
        returned = next((stream[i+1][1] for i in range(len(stream)-2, -1, -1) if stream[i][1] == "return" and stream[i+1][0] == "name"), None)
        found = 0
        for i in range(len(stream)-4):
            if stream[i][1] != returned: continue
            if stream[i+1][1] == "." and stream[i+2][0] == "name": key, after = [("string", stream[i+2][1])], i+3
            elif stream[i+1][1] == "[":
                after = i+2
                while after < len(stream) and stream[after][1] != "]": after += 1
                key, after = stream[i+2:after], after+1
            else: continue
            if after >= len(stream) or stream[after][1] != "=": continue
            rhs = after+1
            relevant = sorted({v for k,v in key if k == "name"})
            if any(v not in domains for v in relevant): raise ValueError("unresolved generated unit name in " + relative)
            environments = [dict(zip(relevant, values)) for values in itertools.product(*(domains[v] for v in relevant))]
            for env in environments:
                name = concat(key, env).lower(); found += 1; generated.add(name)
                if stream[rhs][1] == "{":
                    definition, _ = table(stream, rhs); units[name] = metadata(definition, relative)
                elif [v for _,v in stream[rhs:rhs+4]] == ["VFS", ".", "Include", "("]:
                    end = rhs+4
                    while stream[end][1] != ")": end += 1
                    include = concat(stream[rhs+4:end], env); after_call = end+1
                    if stream[after_call][1] == ".": base = stream[after_call+1][1]
                    elif stream[after_call][1] == "[":
                        close = after_call+1
                        while stream[close][1] != "]": close += 1
                        base = concat(stream[after_call+1:close], env)
                    else: raise ValueError("unresolved included unit key")
                    safe_source(root, include)
                    pending.append((name, base.lower(), relative, {}))
                elif [v for _,v in stream[rhs:rhs+4]] == ["table", ".", "copy", "("]:
                    units[name] = metadata(local_tables[stream[rhs+4][1]], relative)
                elif stream[rhs][1] in providers:
                    provider = safe_source(root, providers[stream[rhs][1]])
                    provider_tokens = read(provider)
                    templates = []
                    for at in range(len(provider_tokens)-1):
                        if provider_tokens[at][1] == "return" and provider_tokens[at+1][1] == "{":
                            candidate, _ = table(provider_tokens, at+1)
                            if "footprintx" in candidate or "objectname" in candidate: templates.append(candidate)
                    if len(templates) != 1: raise ValueError("unresolved unit template " + relative)
                    units[name] = metadata(templates[0], relative)
                else: raise ValueError("unsupported unit generator " + relative)
        if not found: unsupported.append(relative)
    for name, base, source, changes in pending:
        if base not in units: raise ValueError("missing included source unit " + base)
        units[name] = copy.deepcopy(units[base]); units[name]["source"] = source; units[name]["derived_from"] = base
        units[name].update(changes)
    return units, generated, unsupported


def safe_source(root, relative):
    if "\\" in relative or PurePosixPath(relative).is_absolute() or any(p in (".", "..") for p in PurePosixPath(relative).parts):
        raise ValueError("unsafe source path " + relative)
    path = (root / relative).resolve()
    if root.resolve() not in path.parents: raise ValueError("source path escapes BAR root")
    return path


def draw_order(meta):
    def true(value): return value is True or value == 1 or value in ("true", "1")
    if meta["canfly"] is UNKNOWN or any(v is UNKNOWN for v in meta["flags"].values()): return None
    if true(meta["canfly"]): return 2
    if any(true(v) for v in meta["flags"].values()): return 3
    if meta["speed"] is UNKNOWN: return None
    try: return 0 if float(meta["speed"] or 0) == 0 else 1
    except (ValueError, TypeError): return 0


def png_info(raw):
    if not raw.startswith(b"\x89PNG\r\n\x1a\n"): raise ValueError("not a PNG asset")
    pos, chunks, compressed = 8, {}, []
    while pos < len(raw):
        if pos+12 > len(raw): raise ValueError("truncated PNG")
        length = struct.unpack(">I", raw[pos:pos+4])[0]; kind = raw[pos+4:pos+8]
        end = pos+12+length
        if end > len(raw): raise ValueError("truncated PNG chunk")
        data = raw[pos+8:pos+8+length]
        if zlib.crc32(kind+data)&0xffffffff != struct.unpack(">I",raw[pos+8+length:end])[0]: raise ValueError("PNG CRC mismatch")
        if kind == b"IDAT": compressed.append(data)
        else: chunks[kind] = data
        pos = end
        if kind == b"IEND": break
    if b"IEND" not in chunks or pos != len(raw) or len(chunks.get(b"IHDR",b"")) != 13: raise ValueError("incomplete PNG")
    width,height,depth,color,compression,filtering,interlace = struct.unpack(">IIBBBBB",chunks[b"IHDR"])
    if not (0<width<=1024 and 0<height<=1024 and depth==8 and color in (3,4,6) and compression==filtering==0 and interlace in (0,1)): raise ValueError("unsupported icon PNG format")
    bpp={3:1,4:2,6:4}[color]
    passes=[(width,height)] if not interlace else [(max(0,(width-x+dx-1)//dx),max(0,(height-y+dy-1)//dy))
        for x,y,dx,dy in [(0,0,8,8),(4,0,8,8),(0,4,4,8),(2,0,4,4),(0,2,2,4),(1,0,2,2),(0,1,1,2)]]
    expected=sum(rows*(cols*bpp+1) for cols,rows in passes if cols and rows)
    decoder=zlib.decompressobj(); data=decoder.decompress(b"".join(compressed),expected+1)
    if not decoder.eof or decoder.unused_data or len(data)!=expected: raise ValueError("invalid PNG pixel stream")
    white=True; transparent=False; visible=0; cursor=0
    palette=chunks.get(b"PLTE",b""); alpha=chunks.get(b"tRNS",b"")
    for columns,rows in passes:
        if not columns or not rows: continue
        row_bytes=columns*bpp; previous=bytearray(row_bytes)
        for row in range(rows):
            mode=data[cursor]; current=bytearray(data[cursor+1:cursor+1+row_bytes]);cursor+=row_bytes+1
            if mode>4: raise ValueError("unknown PNG filter")
            for index in range(row_bytes):
                a=current[index-bpp] if index>=bpp else 0; b=previous[index]; c=previous[index-bpp] if index>=bpp else 0
                if mode==1: predict=a
                elif mode==2: predict=b
                elif mode==3: predict=(a+b)//2
                elif mode==4:
                    p=a+b-c; distances=(abs(p-a),abs(p-b),abs(p-c)); predict=(a,b,c)[distances.index(min(distances))]
                else: predict=0
                current[index]=(current[index]+predict)&255
            for x in range(columns):
                pixel=current[x*bpp:(x+1)*bpp]
                if color==6: r,g,b,a=pixel
                elif color==4: r=g=b=pixel[0]; a=pixel[1]
                else:
                    ix=pixel[0]
                    if 3*ix+3>len(palette): raise ValueError("invalid PNG palette index")
                    r,g,b=palette[3*ix:3*ix+3]; a=alpha[ix] if ix<len(alpha) else 255
                transparent |= a<255
                if a: visible+=1; white &= r==g==b==255
            previous=current
    return dict(width=width,height=height,white_alpha=bool(visible and white and transparent),has_transparency=transparent)


def read_commit(root):
    git=root/".git"
    if git.is_file(): git=(root/git.read_text().strip().removeprefix("gitdir: ")).resolve()
    if not (git/"HEAD").is_file(): return None
    head=(git/"HEAD").read_text().strip()
    if head.startswith("ref: "):
        ref=head[5:]; path=git/ref
        if path.is_file(): head=path.read_text().strip()
        elif (git/"packed-refs").is_file(): head=next((line.split()[0] for line in (git/"packed-refs").read_text().splitlines() if line.endswith(" "+ref)),"")
        else: return None
    return head if re.fullmatch(r"[0-9a-fA-F]{40}",head) else None


def export_icons(bar_root, source_commit=None):
    root=Path(bar_root).resolve(); source_files={}
    def source(relative):
        raw=(root/relative).read_bytes(); source_files[relative]=hashlib.sha256(raw).hexdigest(); return raw.decode("utf-8-sig")
    stream=tokens(source("gamedata/icontypes.lua")); begin=next((i+3 for i in range(len(stream)-3) if [v for _,v in stream[i:i+3]]==["local","icontypes","="]),None)
    if begin is None: raise ValueError("missing source icontypes table")
    original, after=table(stream,begin)
    if stream[after:] != tokens(ICON_POSTPROCESS): raise ValueError("unreviewed icon postprocessing; refusing guessed loop semantics")
    post=tokens(source("gamedata/alldefs_post.lua"))
    expected=tokens("if not uDef.icontype then uDef.icontype = name end")
    if not any(post[i:i+len(expected)]==expected for i in range(len(post))): raise ValueError("source no longer defaults icontype to unit name")
    notice=source("license_icons.txt"); source("LICENSE.md")
    units, generated, unsupported=read_units(root,source_files)
    for name, meta in units.items():
        if name in original and original[name].get("draworder") is None: original[name]["draworder"]=draw_order(meta)
    types={}
    for name, params in original.items():
        types[name]=params
        size=params.get("size")
        types[name+"_scav"]={"size":1 if size is None or size is False else size,"draworder":params.get("draworder")}
        if params.get("bitmap"): types[name+"_scav"]["bitmap"]=params["bitmap"].replace("/","/inverted/")
    # The authored icon namespace also names dynamic units whose literal unit
    # table is constructed elsewhere. Preserve those default-name definitions;
    # they are labeled rather than fabricated as a parsed UnitDef.
    fallbacks=[]
    for name in original:
        if name not in units and name not in ("default","blank"):
            units[name]=dict(override=None,speed=UNKNOWN,canfly=False,flags={},source="gamedata/icontypes.lua",icon_named=True); fallbacks.append(name)
    # Audit the conditional source-generated scav unit names when those source
    # files exist. Source fixtures exercise the same declared suffix behavior.
    for relative in ("gamedata/unitdefs_post.lua","gamedata/scavengers/unitdef_post.lua","gamedata/scavengers/unitdef_changes.lua"):
        if (root/relative).is_file():
            content=source(relative)
            if relative.endswith("unitdef_changes.lua") and any(v=="icontype" for _,v in tokens(content)):
                raise ValueError("new scav custom icon override needs review")
    for name,meta in list(units.items()):
        if any(part in name for part in ("_scav","critter","raptor")): continue
        clone=copy.deepcopy(meta); override=name if meta["override"] is None or meta["override"] is False else meta["override"]
        clone["override"]=override if "_scav" in override else override+"_scav"; clone["derived_from"]=name
        units.setdefault(name+"_scav",clone)
    assets={}; by_hash={}
    for params in types.values():
        path=params.get("bitmap")
        if path is None: continue
        if not isinstance(path,str) or not path.startswith("icons/") or not path.endswith(".png"): raise ValueError("unexpected icon asset path")
        full=safe_source(root,path)
        if (root/"icons").resolve() not in full.parents: raise ValueError("icon path escapes icons directory")
        asset=path[6:]
        if asset in assets: continue
        raw=full.read_bytes(); digest=hashlib.sha256(raw).hexdigest(); assets[asset]=digest
        if digest not in by_hash: by_hash[digest]=dict(raw=raw,paths=[],info=png_info(raw))
        by_hash[digest]["paths"].append(asset)
    embedded={}; canonical_assets={}
    for digest,group in by_hash.items():
        names=sorted(group["paths"]); key=names[0]
        embedded[key]=dict(group["info"],sha256=digest,bytes=len(group["raw"]),source_paths=names,
                           data_url="data:image/png;base64,"+base64.b64encode(group["raw"]).decode("ascii"))
        for name in names: canonical_assets[name]=key
    mapping={}
    for name,meta in sorted(units.items()):
        icon_type=name if meta["override"] is None or meta["override"] is False else meta["override"]
        params=types.get(icon_type,{})
        bitmap=params.get("bitmap"); asset=bitmap[6:] if bitmap else None
        size=params.get("size")
        if size is not None and (type(size) not in (int,float) or not math.isfinite(size) or size<0): raise ValueError("bad icon size")
        mapping[name]=dict(icon_type=icon_type,asset=canonical_assets.get(asset),source_asset=asset,size=size,
                           radius_adjust=params.get("radiusadjust"),draw_order=params.get("draworder"),source_unit=meta["source"],
                           status="source_png" if asset else "unknown_icon_type" if not params else "engine_default_bitmap_unavailable")
        if meta.get("derived_from"): mapping[name]["derived_from"]=meta["derived_from"]
    return dict(schema_version=1,provenance=dict(project="Beyond All Reason",source_commit=source_commit or read_commit(root),
        source_files=dict(sorted(source_files.items())),license=dict(path="license_icons.txt",text=notice,sha256=source_files["license_icons.txt"]),
        rules="alldefs default name; literal overrides; audited icon drawOrder and inverted scav loop; no Lua executed or images edited",
        generated_unit_names=sorted(generated),icon_named_fallbacks=sorted(fallbacks),unparsed_unit_generators=unsupported,
        source_png_paths=len(assets),embedded_pngs=len(embedded),source_png_bytes=sum(len(g["raw"]) for g in by_hash.values()),
        source_pristine_claim=False,commit_method="explicit or filesystem HEAD/ref read; no Git process",native_calls=0),units=mapping,icons=dict(sorted(embedded.items())))


def encode_export(data):
    return (json.dumps(data,sort_keys=True,separators=(",",":"),ensure_ascii=False,allow_nan=False)+"\n").encode("utf-8")


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bar-root",type=Path,default=Path("D:/code/BAR/Beyond-All-Reason"))
    parser.add_argument("--out",type=Path,default=Path(__file__).resolve().parents[1]/"crates/ach-runner/viewer/bar-icons.json")
    parser.add_argument("--source-commit")
    parser.add_argument("--check",action="store_true")
    args=parser.parse_args()
    try:
        source_root=args.bar_root.resolve(); output=args.out.resolve()
        if output==source_root or source_root in output.parents:
            raise ValueError("output must remain outside the read-only BAR source tree")
        data=export_icons(args.bar_root,args.source_commit); encoded=encode_export(data)
        if args.check:
            if args.out.read_bytes()!=encoded: raise ValueError("generated icon bundle differs from source")
        else:
            args.out.parent.mkdir(parents=True,exist_ok=True); args.out.write_bytes(encoded)
        print(f"{len(data['units'])} unit mappings, {len(data['icons'])} deduplicated PNGs, {len(encoded)} JSON bytes; source untouched.")
    except (OSError,ValueError) as error: parser.exit(1,"Icon export refused: "+str(error)+"\n")


if __name__=="__main__": main()
