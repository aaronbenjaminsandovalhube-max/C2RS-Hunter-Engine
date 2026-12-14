import importlib.util
from pathlib import Path
import tempfile
import unittest

spec = importlib.util.spec_from_file_location(
    'third_party_notices', Path(__file__).with_name('third_party_notices.py'))
notices = importlib.util.module_from_spec(spec)
spec.loader.exec_module(notices)

APACHE = 'Apache License\nsynthetic terms\nEND OF TERMS AND CONDITIONS'


class NoticesTests(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)

    def package(self, name, license, files=(), source='registry'):
        folder = self.root / name
        folder.mkdir()
        (folder / 'Cargo.toml').write_text('synthetic')
        for file, text in files:
            path = folder / file
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return {'id': name, 'name': name, 'version': '1.0.0', 'license': license,
                'source': source, 'manifest_path': str(folder / 'Cargo.toml')}

    def test_only_normal_external_dependencies_of_the_bundled_packages(self):
        packages = [self.package(name, 'MIT', source=source) for name, source in (
            ('app', None), ('local', None), ('direct', 'registry'), ('deep', 'registry'),
            ('dev-only', 'registry'), ('build-only', 'registry'), ('unused', 'registry'))]

        def node(name, *deps):
            return {'id': name, 'deps': [
                {'pkg': pkg, 'dep_kinds': [{'kind': kind}]} for pkg, kind in deps]}

        metadata = {'packages': packages, 'workspace_members': ['app', 'local'], 'resolve': {'nodes': [
            node('app', ('local', None), ('dev-only', 'dev'), ('build-only', 'build')),
            node('local', ('direct', None)), node('direct', ('deep', None)), node('deep'),
            node('dev-only'), node('build-only'), node('unused')]}}
        found = notices.dependencies(metadata, ('app',))
        self.assertEqual(sorted(p['name'] for p in found), ['deep', 'direct'])
        with self.assertRaisesRegex(ValueError, 'absent'):
            notices.dependencies(metadata, ('app', 'absent'))

    def test_license_files_are_included_once_including_nested_ones(self):
        shared = 'synthetic MIT text'
        first = self.package('first', 'MIT', [('LICENSE-MIT', shared), ('fonts/OFL.txt', 'font terms'),
                                              ('src/license.rs', 'code, not a license')])
        second = self.package('second', 'MIT', [('LICENSE', shared + '\r\n')])
        text = notices.render([second, first, first]).decode()
        self.assertEqual(text.count(shared), 1)
        self.assertEqual(text.count('first 1.0.0'), 1)
        self.assertIn('fonts/OFL.txt: text', text)
        self.assertIn('font terms', text)
        self.assertNotIn('code, not a license', text)
        self.assertNotIn(str(self.root), text)

    def test_crate_without_a_file_uses_the_standard_apache_text(self):
        donor = self.package('donor', 'Apache-2.0', [('LICENSE-APACHE', APACHE)])
        bare = self.package('bare', 'MIT OR Apache-2.0')
        boost = self.package('boost', 'BSL-1.0')
        text = notices.render([donor, bare, boost]).decode()
        self.assertIn('Appendix: Apache License 2.0', text)
        self.assertIn('used under Apache-2.0', text)
        self.assertIn('Boost Software License', text)

    def test_the_compiled_in_lua_comes_with_its_own_notice(self):
        packages = [self.package('app', 'MIT', source=None),
                    self.package('lua-src', 'MIT', [
                        ('LICENSE', 'synthetic crate terms'),
                        ('lua-5.4.0/lua.h', '#define X 1\n/****\n* Copyright (C) synthetic Lua\n*\n'
                                            '* synthetic Lua terms\n****/\n')])]
        metadata = {'packages': packages, 'workspace_members': ['app'], 'resolve': {'nodes': [
            {'id': 'app', 'deps': [{'pkg': 'lua-src', 'dep_kinds': [{'kind': 'build'}]}]},
            {'id': 'lua-src', 'deps': []}]}}
        found = notices.dependencies(metadata, ('app',))
        self.assertEqual([p['name'] for p in found], ['lua-src'])
        text = notices.render(found).decode()
        self.assertIn('synthetic crate terms', text)
        self.assertIn('lua-5.4.0/lua.h: text', text)
        self.assertIn('Copyright (C) synthetic Lua\n\nsynthetic Lua terms', text)
        self.assertNotIn('#define', text)

    def test_mlua_sys_uses_the_license_text_of_mlua(self):
        repo = 'https://example.invalid/mlua'
        mlua = dict(self.package('mlua', 'MIT', [('LICENSE', 'synthetic mlua terms')]), repository=repo)
        sys = dict(self.package('mlua-sys', 'MIT'), repository=repo)
        text = notices.render([sys, mlua]).decode()
        self.assertEqual(text.count('synthetic mlua terms'), 1)
        self.assertIn('mlua-sys 1.0.0', text)
        self.assertIn('uses its license text (mlua 1.0.0)', text)
        # Only with the crate of the same repository and license, present and with a text.
        other = dict(mlua, repository='https://example.invalid/other')
        for donors in ([sys], [sys, other], [sys, dict(self.package('mlua2', 'MIT'), name='mlua')]):
            with self.assertRaises(ValueError):
                notices.render(donors)
        with self.assertRaisesRegex(ValueError, 'mlua-sys'):
            notices.render([dict(sys, license='Apache-2.0'), mlua])

    def test_crate_whose_terms_cannot_be_included_fails(self):
        for name, license in (('mit', 'MIT'), ('apache', 'Apache-2.0')):
            with self.assertRaisesRegex(ValueError, name):
                notices.render([self.package(name, license)])


if __name__ == '__main__':
    unittest.main()
