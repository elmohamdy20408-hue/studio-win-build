#!/usr/bin/env python3
"""Source-audit consistency checks. These do not qualify editing workflows."""
import importlib.util
import json
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'assets/software-library'

class CapabilityMapTests(unittest.TestCase):
    def setUp(self):
        self.requested = json.loads((DATA / 'requested-programs.json').read_text())
        self.mapping = json.loads((DATA / 'capability-map.json').read_text())

    def test_exact_original_order_and_names(self):
        self.assertEqual([(x['id'], x['name']) for x in self.requested['entries']],
                         [(x['id'], x['name']) for x in self.mapping['entries']])
        self.assertEqual([x['id'] for x in self.mapping['entries']], list(range(1, 81)))
        self.assertEqual(sum(x['name'] == 'Cinema 4D' for x in self.mapping['entries']), 2)

    def test_categories_and_source_files_are_real(self):
        groups = self.mapping['categories']
        self.assertEqual(len(groups), 10)
        by_id = {g['id']: g for g in groups}
        for row, original in zip(self.mapping['entries'], self.requested['entries']):
            self.assertEqual(by_id[row['category_id']]['category'], original['category'])
        for group in groups:
            self.assertTrue(group['source_audit_only'])
            self.assertFalse(group['program_equivalence_verified'])
            for path in group['source_files']:
                self.assertTrue((ROOT / path).is_file(), path)
            self.assertTrue(group['remaining_gate'])

    def test_no_entries_silently_qualified(self):
        for row in self.mapping['entries']:
            self.assertEqual(row['status'], 'not_audited')
            self.assertFalse(row['program_equivalence_verified'])
        for row in self.requested['entries']:
            self.assertEqual(row['status'], 'not_audited')
            self.assertFalse(row['native_equivalence_verified'])
            self.assertFalse(row['gui_export_verified'])

    def test_generation_is_idempotent(self):
        paths = [DATA / 'capability-map.json', ROOT / 'crates/concat/ui/dialogs/software-roadmap.slint']
        before = [p.read_bytes() for p in paths]
        spec = importlib.util.spec_from_file_location('map_capabilities', Path(__file__).with_name('map_capabilities.py'))
        generator = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(generator)
        generator.generate()
        self.assertEqual(before, [p.read_bytes() for p in paths])

if __name__ == '__main__':
    unittest.main()
