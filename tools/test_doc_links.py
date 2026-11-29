"""Relative links and anchors in the tracked Markdown files resolve.

Also keeps the documentation index and the hand-written tables of contents
complete. External links are not fetched.
"""
from collections import Counter
from pathlib import Path
import re
import subprocess
import unittest
from urllib.parse import unquote

ROOT = Path(__file__).resolve().parents[1]
INDEX = 'docs/README.md'
WITH_CONTENTS = ('docs/REGRESSION.md', 'docs/SPECIES-VARIANTS.md')
LINK = re.compile(r'\]\(\s*<?([^()<>\s]+(?:\([^()\s]*\)[^()<>\s]*)*)>?(?:\s+"[^"]*")?\s*\)')
REFERENCE = re.compile(r'^\s{0,3}\[[^\]^]+\]:\s+<?([^\s>]+)>?', re.MULTILINE)
HTML = re.compile(r'(?:href|src)="([^"]+)"')


def prose(text):
    """The text without fenced code blocks."""
    lines, fence = [], None
    for line in text.splitlines():
        marker = re.match(r'\s*(`{3,}|~{3,})', line)
        if fence:
            if marker and marker.group(1).startswith(fence):
                fence = None
        elif marker:
            fence = marker.group(1)
        else:
            lines.append(line)
    return '\n'.join(lines)


def headings(text):
    """`(level, anchor)` for each heading, with GitHub's anchor names."""
    seen, found = Counter(), []
    for marks, title in re.findall(r'^(#{1,6})\s+(.*?)\s*#*$', prose(text), re.MULTILINE):
        title = re.sub(r'\[([^\]]*)\]\([^)]*\)', r'\1', title)
        slug = re.sub(r'[^\w\- ]', '', title.lower()).replace(' ', '-')
        found.append((len(marks), f'{slug}-{seen[slug]}' if seen[slug] else slug))
        seen[slug] += 1
    return found


def links(text):
    body = re.sub(r'(`+)(?:(?!\1).)+?\1', '', prose(text))
    return [target for pattern in (LINK, REFERENCE, HTML) for target in pattern.findall(body)]


class ParsingTests(unittest.TestCase):
    def test_anchors_follow_github(self):
        text = ('## 8. P5: `records`, [Field](x.md) Guide — skins (D36-D39)\n'
                '## Again\n## Again\n```\n## not a heading\n```\n')
        self.assertEqual([anchor for _, anchor in headings(text)],
                         ['8-p5-records-field-guide--skins-d36-d39', 'again', 'again-1'])

    def test_links_skip_code(self):
        text = ('[a](one.md#x) `[b](two.md)`\n```\n[c](three.md)\n```\n'
                '<img src="four.png">\n[d]: five.md\n[e](six_(1).md)\n')
        self.assertEqual(sorted(links(text)), ['five.md', 'four.png', 'one.md#x', 'six_(1).md'])


class RepositoryTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        listed = subprocess.check_output(['git', '-C', str(ROOT), 'ls-files', '-z']).decode()
        # A file removed but not yet committed is gone for this check too.
        cls.files = {name for name in listed.split('\0') if name and (ROOT / name).exists()}
        cls.folders = {parent.as_posix() for name in cls.files for parent in Path(name).parents}
        cls.documents = {name: (ROOT / name).read_text(encoding='utf-8')
                         for name in cls.files if name.endswith('.md')}

    def resolve(self, source, target):
        """The repository path and anchor a relative link points to."""
        path, _, anchor = target.partition('#')
        if not path:
            return source, unquote(anchor)
        base = ROOT if path.startswith('/') else (ROOT / source).parent
        resolved = (base / unquote(path).lstrip('/')).resolve()
        try:
            return resolved.relative_to(ROOT).as_posix(), unquote(anchor)
        except ValueError:
            return None, anchor

    def test_relative_links_and_anchors_resolve(self):
        broken = []
        for source, text in sorted(self.documents.items()):
            for target in links(text):
                if re.match(r'[a-zA-Z][a-zA-Z0-9+.-]*:', target):
                    continue
                path, anchor = self.resolve(source, target)
                if path not in self.files and path not in self.folders:
                    broken.append(f'{source}: {target} (no such tracked file)')
                elif anchor and path in self.documents:
                    if anchor not in {name for _, name in headings(self.documents[path])}:
                        broken.append(f'{source}: {target} (no such heading)')
        self.assertEqual(broken, [])

    def test_index_lists_every_guide(self):
        listed = {self.resolve(INDEX, target)[0] for target in links(self.documents[INDEX])}
        guides = {name for name in self.documents
                  if re.fullmatch(r'docs/[^/]+\.md', name) and name != INDEX}
        self.assertEqual(sorted(guides - listed), [])

    def test_contents_list_every_section(self):
        for name in WITH_CONTENTS:
            text = self.documents[name]
            listed = {target[1:] for target in links(text) if target.startswith('#')}
            sections = {anchor for level, anchor in headings(text) if level == 2}
            self.assertEqual(sorted(sections - listed - {'contents'}), [], name)


if __name__ == '__main__':
    unittest.main()
