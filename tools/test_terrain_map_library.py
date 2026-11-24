import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
MAPS = ROOT / 'terrain-map-library/maps'

class TerrainMapLibrary(unittest.TestCase):
    def test_geometry_and_masks(self):
        maps = {p.stem: json.loads(p.read_text()) for p in MAPS.glob('*.json')}
        self.assertEqual(set(maps), {'open', 'isthmus', 'hills', 'valley', 'ridge-pass', 'plateau', 'choke-narrow', 'choke-wide'})
        def height(m, x, z):
            g = m['heights']
            return g['values'][z * g['cols'] + x]
        for m in maps.values():
            g = m['heights']
            self.assertEqual((m['width'], m['depth']), (6144, 3072))
            self.assertEqual(len(g['values']), g['cols'] * g['rows'])
            self.assertTrue(m['content_hash'].startswith('authored-sha256:'))
            self.assertTrue(m['passability'])
            for layer in m['passability']:
                self.assertEqual(len(layer['passable']), layer['cols'] * layer['rows'])
        self.assertEqual(len(set(maps['open']['heights']['values'])), 1)
        self.assertGreater(height(maps['hills'], 24, 12), height(maps['hills'], 0, 0) + 50)
        self.assertLess(height(maps['valley'], 48, 24), height(maps['valley'], 48, 0) - 50)
        self.assertLess(height(maps['isthmus'], 48, 0), maps['isthmus']['water_level'])
        self.assertGreater(height(maps['isthmus'], 48, 24), maps['isthmus']['water_level'])
        self.assertLess(height(maps['ridge-pass'], 48, 24), height(maps['ridge-pass'], 48, 4) - 100)
        plateau = maps['plateau']
        self.assertGreater(height(plateau, 48, 24), height(plateau, 0, 0) + 100)
        self.assertEqual(height(plateau, 48, 24), height(plateau, 52, 24))
        for name, expected in [('choke-narrow', 64), ('choke-wide', 2048)]:
            layer = next(v for v in maps[name]['passability'] if v['movement_class'] == 'htank4')
            x = 48
            passable = [z for z in range(layer['rows']) if layer['passable'][z * layer['cols'] + x]]
            self.assertEqual(len(passable) * layer['cell_size_z'], expected)
            self.assertEqual(passable, list(range(min(passable), max(passable) + 1)))
            # The bottleneck extends continuously across the ridge, not just one column.
            for col in range(44, 52):
                self.assertEqual([z for z in range(layer['rows']) if layer['passable'][z * layer['cols'] + col]], passable)
        self.assertGreater(64, 2 * 28.21)
        self.assertLess(64, 2 * 28.21 + 10)
        for layer in maps['isthmus']['passability']:
            self.assertFalse(layer['passable'][0 * layer['cols'] + 48])
            self.assertTrue(layer['passable'][24 * layer['cols'] + 48])

if __name__ == '__main__':
    unittest.main()

