"""Offline synthetic BAR source/icon export tests; no native or Git calls."""
import base64
import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
import zlib

spec = importlib.util.spec_from_file_location("replay_icons", Path(__file__).with_name("export-replay-icons.py"))
icons = importlib.util.module_from_spec(spec)
spec.loader.exec_module(icons)


def png(red=255):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", 1, 1, 8, 6, 0, 0, 0)) + chunk(b"IDAT", zlib.compress(bytes([0, red, 255, 255, 128]))) + chunk(b"IEND", b"")


class ExportTests(unittest.TestCase):
    def source(self, root):
        (root / "gamedata").mkdir()
        (root / "units").mkdir()
        (root / "icons/inverted").mkdir(parents=True)
        (root / "license_icons.txt").write_text("Synthetic test icon notice; not BAR artwork.")
        (root / "LICENSE.md").write_text("Synthetic fixture only.")
        (root / "gamedata/alldefs_post.lua").write_text("if not uDef.icontype then uDef.icontype = name end")
        (root / "gamedata/icontypes.lua").write_text('''local icontypes = {
          scout={bitmap="icons/scout.png",size=1.25,radiusadjust=2},
          commander={bitmap="icons/command.png",size=2},
          default={size=1,radiusadjust=1,drawOrder=1},
        }\n''' + icons.ICON_POSTPROCESS)
        (root / "units/scout.lua").write_text('return { scout={speed=50, canfly=false, ignored=Spring.GetModOptions().value * 2, customparams={}} }')
        (root / "units/commander.lua").write_text('return { commander={speed=30, customparams={iscommander=true}} }')
        (root / "units/variant.lua").write_text('return { variant={icontype="commander",speed=30,customparams={iscommander=true}} }')
        (root / "units/unknown.lua").write_text('return { unknown={icontype="not_defined",speed=0} }')
        for asset in ("scout.png", "command.png"):
            (root / "icons" / asset).write_bytes(png())
            (root / "icons/inverted" / asset).write_bytes(png(0))
        return root

    def test_source_default_override_scav_loop_unknown_and_pixel_dedup(self):
        with tempfile.TemporaryDirectory() as directory:
            root = self.source(Path(directory))
            data = icons.export_icons(root, source_commit="a" * 40)
            self.assertEqual(data["schema_version"], 1)
            self.assertEqual(data["units"]["scout"]["icon_type"], "scout")
            self.assertEqual(data["units"]["scout"]["size"], 1.25)
            self.assertEqual(data["units"]["scout"]["radius_adjust"], 2)
            self.assertEqual(data["units"]["variant"]["icon_type"], "commander")
            self.assertEqual(data["units"]["variant"]["draw_order"], 3)
            self.assertEqual(data["units"]["scout_scav"]["icon_type"], "scout_scav")
            self.assertIsNone(data["units"]["scout_scav"]["radius_adjust"], "source loop does not copy radiusadjust")
            self.assertTrue(data["units"]["scout_scav"]["source_asset"].startswith("inverted/"))
            self.assertIsNone(data["units"]["unknown"]["asset"], "never guess another unit's icon")
            self.assertEqual(len(data["icons"]), 2, "identical bytes under multiple asset names are embedded once")
            for value in data["icons"].values():
                raw = base64.b64decode(value["data_url"].split(",", 1)[1])
                self.assertEqual(hashlib.sha256(raw).hexdigest(), value["sha256"])
                self.assertEqual((value["width"], value["height"]), (1, 1))
            self.assertEqual({v["white_alpha"] for v in data["icons"].values()}, {False, True})

    def test_reproducible_source_hashes_and_untouched_assets(self):
        with tempfile.TemporaryDirectory() as directory:
            root = self.source(Path(directory))
            before = {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*") if p.is_file()}
            first = icons.encode_export(icons.export_icons(root, source_commit="b" * 40))
            self.assertEqual(first, icons.encode_export(icons.export_icons(root, source_commit="b" * 40)))
            data = json.loads(first)
            self.assertEqual(data["provenance"]["source_commit"], "b" * 40)
            for path, digest in data["provenance"]["source_files"].items():
                self.assertEqual(hashlib.sha256(before[path]).hexdigest(), digest)
            self.assertEqual(before, {p.relative_to(root).as_posix(): p.read_bytes() for p in root.rglob("*") if p.is_file()})

    def test_traversal_missing_and_corrupt_png_refused(self):
        for failure in ("traversal", "missing", "bad_png", "bad_crc"):
            with self.subTest(failure=failure), tempfile.TemporaryDirectory() as directory:
                root = self.source(Path(directory))
                if failure == "traversal":
                    path = root / "gamedata/icontypes.lua"
                    path.write_text(path.read_text().replace("icons/scout.png", "icons/../secret.png"))
                elif failure == "missing":
                    (root / "icons/scout.png").unlink()
                elif failure == "bad_png":
                    (root / "icons/scout.png").write_bytes(b"not PNG")
                else:
                    data = bytearray(png()); data[-1] ^= 1
                    (root / "icons/scout.png").write_bytes(data)
                with self.assertRaises((ValueError, FileNotFoundError)):
                    icons.export_icons(root)

    def test_changed_postprocess_or_dynamic_icon_override_is_not_silently_guessed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = self.source(Path(directory))
            path = root / "gamedata/icontypes.lua"
            path.write_text(path.read_text().replace('"/inverted/"', '"/different/"'))
            with self.assertRaises(ValueError):
                icons.export_icons(root)
        with tempfile.TemporaryDirectory() as directory:
            root = self.source(Path(directory))
            (root / "units/variant.lua").write_text('return {variant={icontype=Spring.GetModOptions().icon}}')
            with self.assertRaises(ValueError):
                icons.export_icons(root)

    def test_dynamic_included_variant_inherits_explicit_icon_override(self):
        with tempfile.TemporaryDirectory() as directory:
            root = self.source(Path(directory))
            (root / "units/generated.lua").write_text('''local unitsTable={}
for i=2,3 do
unitsTable["decoylvl" .. i] = VFS.Include("units/variant.lua")["variant"]
unitsTable["decoylvl" .. i].customparams.isdecoycommander=true
end
return unitsTable''')
            data = icons.export_icons(root)
            for name in ("decoylvl2", "decoylvl3"):
                self.assertEqual(data["units"][name]["icon_type"], "commander")
                self.assertEqual(data["units"][name]["draw_order"], 3)

    def test_zero_size_default_without_bitmap_and_adam7_preserve_source_semantics(self):
        with tempfile.TemporaryDirectory() as directory:
            root=self.source(Path(directory))
            path=root/"gamedata/icontypes.lua"
            path.write_text(path.read_text().replace("size=1.25", "size=0"))
            (root/"units/defaulted.lua").write_text('return {defaulted={icontype="default",speed=0}}')
            data=icons.export_icons(root)
            self.assertEqual(data["units"]["scout"]["size"],0)
            self.assertEqual(data["units"]["scout_scav"]["size"],0,"Lua zero is truthy in params.size or 1")
            self.assertIsNone(data["units"]["defaulted"]["asset"])
            self.assertEqual(data["units"]["defaulted"]["status"],"engine_default_bitmap_unavailable")
            raw=bytearray(png());raw[28]=1
            raw[29:33]=struct.pack(">I",zlib.crc32(raw[12:29])&0xffffffff)
            self.assertTrue(icons.png_info(bytes(raw))["white_alpha"])

    def test_two_stage_literal_key_generator_is_resolved_without_execution(self):
        with tempfile.TemporaryDirectory() as directory:
            root=self.source(Path(directory))
            (root/"units/generated.lua").write_text('''local levels={"easy","hard"}
local parameters={}
for _,level in pairs(levels) do parameters[level]={} end
local units={}
for difficulty,stats in pairs(parameters) do
units["boss_" .. difficulty]={icontype="commander",speed=30}
end
return units''')
            data=icons.export_icons(root)
            self.assertEqual(data["units"]["boss_easy"]["icon_type"],"commander")
            self.assertEqual(data["units"]["boss_hard"]["icon_type"],"commander")

    def test_cli_cannot_write_into_source_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root=self.source(Path(directory))
            result=subprocess.run([sys.executable,"-B",str(Path(__file__).with_name("export-replay-icons.py")),
                "--bar-root",str(root),"--out",str(root/"icons/forbidden.json")],capture_output=True,text=True)
            self.assertNotEqual(result.returncode,0)
            self.assertIn("read-only BAR source tree",result.stderr)
            self.assertFalse((root/"icons/forbidden.json").exists())


if __name__ == "__main__":
    unittest.main()
