"""scripts/validate_recipe.py agrees with the Rust loader and the committed recipes."""
from pathlib import Path
import re
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'scripts'))
import validate_recipe as v  # noqa: E402

GOOD = '''[recipe]
id = "my-pack"
name = "My pack"
version = "1"
base = "c2-vanilla"

[[mods]]
id = "x"
credit = "A"
url = "https://example.com"
[mods.files]
"HUNTDAT/A.CAR" = "sha256:%s"
''' % ('ab' * 32)


def check(text, **kw):
    r = v.Report()
    v.check_recipe(text, r, **kw)
    return r


class RecipeLintTests(unittest.TestCase):
    def test_schema_constant_matches_rust(self):
        src = (ROOT / 'pc-ver/crates/c2-mods/src/recipe/schema.rs').read_text()
        rust = int(re.search(r'pub const SCHEMA: u32 = (\d+);', src).group(1))
        self.assertEqual(v.CURRENT_SCHEMA, rust)

    def test_committed_recipes_have_no_errors(self):
        out = subprocess.run(['git', 'ls-files', 'recipes/*.toml'], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout.split()
        recipes = [f for f in out if '/bases/' not in f]
        self.assertTrue(recipes)
        # Credits and links are mandatory; the tracked recipes must be complete.
        for f in recipes:
            r = check((ROOT / f).read_text(encoding='utf-8'))
            self.assertEqual(r.errors, [], f)

    def test_mobile_import_pins_state_their_import_base(self):
        # An imported mod's hashes depend on the game it was imported over
        # (the same APK over Carnivores 2 and over Ice Age gives other
        # files), so the header must carry the `c2-pc mobile ... --base`
        # command that produced the pinned files.
        import tomllib
        out = subprocess.run(['git', 'ls-files', 'recipes/*.toml'], cwd=ROOT,
                             capture_output=True, text=True, check=True).stdout.split()
        found = 0
        for f in (f for f in out if '/bases/' not in f):
            text = (ROOT / f).read_text(encoding='utf-8')
            mods = tomllib.loads(text).get('mods', [])
            if not any(str(m.get('url', '')).startswith('none: made from your own APK')
                       for m in mods):
                continue
            found += 1
            header = [l for l in text.splitlines() if l.startswith('#')]
            self.assertTrue(
                any(re.search(r'c2-pc mobile\s', l) and '--base' in l for l in header),
                f'{f}: no `c2-pc mobile APK --base GAME` command in the header')
        self.assertTrue(found)

    def test_good_submission_passes(self):
        r = check(GOOD, submission=True)
        self.assertEqual((r.errors, r.warnings), ([], []))

    def test_bad_inputs(self):
        bad = {
            'bad hash': GOOD.replace('ab' * 32, 'zz'),
            'no prefix': GOOD.replace('sha256:', ''),
            'number version': GOOD.replace('version = "1"', 'version = 1'),
            'schema too new': GOOD.replace('version = "1"', 'version = "1"\nschema = 4'),
            'no files': GOOD.split('[mods.files]')[0],
            'syntax': '[recipe',
        }
        for name, text in bad.items():
            self.assertTrue(check(text).errors, name)

    def test_credit_and_url_are_mandatory(self):
        bad = {
            'no credit': GOOD.replace('credit = "A"\n', ''),
            'empty credit': GOOD.replace('credit = "A"', 'credit = " "'),
            'placeholder credit': GOOD.replace('"A"', '"to fill in"'),
            'no url': GOOD.replace('url = "https://example.com"\n', ''),
            'placeholder url': GOOD.replace('https://example.com', 'to fill in'),
            'bad scheme': GOOD.replace('https://example.com', 'ftp://example.com'),
            'bare none url': GOOD.replace('https://example.com', 'none'),
        }
        for name, text in bad.items():
            for sub in (False, True):
                r = check(text, submission=sub)
                self.assertTrue(r.errors, (name, sub))
                self.assertIn('x', r.errors[0], name)
        self.assertEqual(check(GOOD.replace('https://', 'http://')).errors, [])
        apk = GOOD.replace('https://example.com', 'none: made from your own APK')
        self.assertEqual(check(apk).errors, [])
        self.assertTrue(check(apk.replace('credit = "A"\n', '')).errors)

    def test_base_credit_and_url(self):
        def base(bid, extra=''):
            r = v.Report()
            v.check_base(f'[base]\nid = "{bid}"\n{extra}\n[files]\n"A" = "sha256:{"ab" * 32}"\n', r)
            return r.errors
        self.assertTrue(base('jphl'))
        self.assertTrue(base('jphl', 'credit = "A"'))
        self.assertEqual(base('jphl', 'credit = "A"\nurl = "https://example.com"'), [])
        self.assertEqual(base('c2-vanilla'), [])

    def test_submission_is_stricter(self):
        self.assertTrue(check(GOOD, submission=True, known_ids={'my-pack'}).errors)

    def test_schema_below_need_is_a_warning(self):
        text = GOOD.replace('version = "1"', 'version = "1"\nschema = 2') + \
            '\n[settings.rules.locks]\nblood = false\n'
        r = check(text)
        self.assertEqual(r.errors, [])
        self.assertTrue(any('schema = 3' in w for w in r.warnings))

    def test_issue_form_block_is_extracted(self):
        body = f'### Title\n\nx\n\n### recipe.toml Contents\n\n```toml\n{GOOD}```\n\n### Cover\n\n_No response_\n'
        self.assertEqual(v.extract_toml(body).strip(), GOOD.strip())
        self.assertIsNone(v.extract_toml('### recipe.toml Contents\n\n_No response_\n'))


if __name__ == '__main__':
    unittest.main()
