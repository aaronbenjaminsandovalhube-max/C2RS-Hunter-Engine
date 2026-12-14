"""Parity map tests with synthetic sources, plus validation of the committed map."""
import json
from pathlib import Path
import tempfile
import unittest

import parity_map
from parity_extract import extract, functions, keys
from regression_audit import Audit
from regression_audit_report import collect

CPP = '''
// void Commented(int x) {
void Walk(int speed)
{
  if (speed) { Log("}"); }
}
static float *Run(void) { return 0; }
void Declared(int);
void ReadLine(char *line)
{
  if (strstr(line, "speed")) Speed = 1;
  /* strstr(line, "dead") */
  if (strstr(line, "climbDist =")) Climb = 1;
}
'''


def fixture(root, entries=''):
    """A repository with one reference, one Rust file and a map."""
    source = root / 'source/c2-source'
    source.mkdir(parents=True)
    (source / 'Resources.cpp').write_text(CPP)
    rust = root / 'pc-ver/crates/demo/src'
    rust.mkdir(parents=True)
    (rust / 'lib.rs').write_text('/// `Walk`\npub fn walk() { key("speed"); }\n#[test]\nfn walks() {}\n')
    (root / 'docs/parity').mkdir(parents=True)
    parity_map.write_inventory(root, parity_map.generate(root))
    (root / parity_map.MAP).write_text(entries)
    return source


def ported(digest, **changes):
    entry = dict(id='c2:Resources.cpp:Walk', status='ported', hash=digest,
                 rust=['pc-ver/crates/demo/src/lib.rs::walk'], evidence='unit_test', tests=['walks'])
    entry.update(changes)
    return '[[item]]\n' + ''.join(f'{k} = {json.dumps(v)}\n' for k, v in entry.items())


class ParityTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.digest = functions(CPP)['Walk'][1]

    def test_extraction_skips_comments_and_declarations(self):
        self.assertEqual(set(functions(CPP)), {'Walk', 'Run', 'ReadLine'})
        self.assertEqual(set(keys(CPP)), {'speed', 'climbDist'})

    def test_hash_follows_the_body_and_ignores_layout(self):
        self.assertEqual(functions(CPP.replace('  if (speed)', '    if (speed)'))['Walk'][1], self.digest)
        self.assertNotEqual(functions(CPP.replace('Log("}")', 'Log("{")'))['Walk'][1], self.digest)

    def test_unreviewed_items_report_leads_without_counting_them(self):
        fixture(self.root)
        result = parity_map.evaluate(self.root)
        self.assertEqual(result['errors'], [])
        rows = {row['kind']: row for row in result['references']}
        self.assertEqual((rows['function']['total'], rows['function']['accounted']), (3, 0))
        self.assertEqual(rows['function']['unreviewed_with_lead'], 1)
        self.assertEqual({i['name'] for i in result['items'] if i['kind'] == 'key' and not i['lead']}, {'climbDist'})

    def test_a_supported_claim_counts(self):
        fixture(self.root, ported(self.digest))
        result = parity_map.evaluate(self.root)
        self.assertEqual(result['errors'], [])
        row = result['references'][0]
        self.assertEqual((row['reviewed'], row['accounted'], row['tested']), (1, 1, 1))

    def test_unsupported_claims_are_errors(self):
        cases = [
            (dict(rust=['pc-ver/crates/demo/src/lib.rs::gone']), 'gone is not defined'),
            (dict(rust=['pc-ver/crates/demo/src/gone.rs']), 'does not exist'),
            (dict(rust=[]), 'needs a rust link'),
            (dict(hash='000000000000'), 'review again'),
            (dict(tests=['gone']), 'test gone was not found'),
            (dict(status='diverged'), 'needs a note'),
            (dict(id='c2:Resources.cpp:Gone'), 'not in the inventory'),
        ]
        fixture(self.root)
        for changes, message in cases:
            with self.subTest(message):
                (self.root / parity_map.MAP).write_text(ported(self.digest, **changes))
                self.assertIn(message, '\n'.join(parity_map.evaluate(self.root)['errors']))

    def test_changed_reference_is_reported_and_absent_reference_is_not(self):
        source = fixture(self.root)
        (source / 'Resources.cpp').write_text(CPP + 'void Added(void) {}\n')
        self.assertIn('inventory differs', parity_map.evaluate(self.root)['errors'][0])
        (source / 'Resources.cpp').unlink()
        source.rmdir()
        result = parity_map.evaluate(self.root)
        self.assertEqual(result['errors'], [])
        self.assertTrue(any('not present' in note for note in result['notes']))
        self.assertEqual(len(extract(self.root / 'missing', 'Resources.cpp')), 0)

    def test_without_the_inventory_only_the_map_is_validated(self):
        fixture(self.root, ported(self.digest))
        (self.root / parity_map.INVENTORY).unlink()
        result = parity_map.evaluate(self.root)
        self.assertEqual(result['errors'], [])
        self.assertTrue(any('check was skipped' in note for note in result['notes']))
        (self.root / parity_map.MAP).write_text(ported(self.digest, rust=['pc-ver/crates/demo/src/lib.rs::gone']))
        self.assertIn('gone is not defined', '\n'.join(parity_map.evaluate(self.root)['errors']))

    def test_audit_report_shows_results_findings_and_history(self):
        fixture(self.root)
        result = parity_map.evaluate(self.root)
        for name in ['audit-1', 'audit-2']:
            audit = self.root / name
            audit.mkdir()
            (audit / 'parity.json').write_text(json.dumps(result))
        report = collect(self.root / 'audit-2', dict(steps=[], pairs=[]), {})
        self.assertEqual({h['audit'] for h in report['parity']['history']}, {'audit-1', 'audit-2'})
        self.assertIn('parity/keys/c2', {f['id'] for f in report['findings']})

    def test_audit_runs_the_check_by_default_and_can_filter_it(self):
        audit = Audit(dict(portable_c_tests=False), self.root / 'audit', only=['parity-map'])
        audit.run()
        self.assertEqual([step['name'] for step in audit.steps], ['parity-map'])
        self.assertTrue((self.root / 'audit/parity.json').is_file())


class CommittedMapTest(unittest.TestCase):
    def test_every_claim_in_the_repository_map_holds(self):
        self.assertEqual(parity_map.evaluate()['errors'], [])


if __name__ == '__main__':
    unittest.main()
