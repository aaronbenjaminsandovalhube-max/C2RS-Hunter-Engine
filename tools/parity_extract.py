"""Extract the parity inventory from reference C++ sources.

Records names, line numbers and body hashes only; no source text is kept.
"""
import hashlib
from pathlib import Path
import re

REFERENCES = {
    'c2': dict(label='Carnivores 2', path='source/c2-source', parser='Resources.cpp'),
    'mee': dict(label="Modder's Edition Engine", path='source/mee-upstream-src/C2_vs2017',
                parser='Resources.cpp'),
}
HEADER = re.compile(r'^[A-Za-z_][\w:<>,\*&\s]*?[\s\*&]((?:\w+::)*\w+)\s*\([^;{}]*\)\s*(?:const\s*)?\{', re.M)
KEY = re.compile(r'str(?:str|icmp|ncmp|nicmp|cmp)\s*\([^"\n;]*"([^"\n]+)"')
KEYWORDS = {'if', 'for', 'while', 'switch', 'return', 'else', 'sizeof'}
TOKEN = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:\\.|[^"\\\n])*"|\'(?:\\.|[^\'\\\n])*\'', re.S)


def clean(text, strings=False):
    """Source without comments (and, optionally, literal contents); line numbers are kept."""
    def replace(match):
        token = match[0]
        if token.startswith('/'):
            return '\n' * token.count('\n') or ' '
        return token[0] * 2 if strings else token
    return TOKEN.sub(replace, text.replace('\r', ''))


def body_end(text, opening):
    depth = 0
    for position in range(opening, len(text)):
        if text[position] == '{':
            depth += 1
        elif text[position] == '}':
            depth -= 1
            if not depth:
                return position + 1
    return len(text)


def functions(text):
    """{name: (line, hash)}; conditional variants of one name share an entry."""
    code, shape = clean(text), clean(text, strings=True)
    found = {}
    for match in HEADER.finditer(shape):
        name = match[1].split('::')[-1]
        if name in KEYWORDS:
            continue
        line = shape.count('\n', 0, match.start(1)) + 1
        body = shape[match.start():body_end(shape, match.end() - 1)]
        # Literals are blanked for brace matching, so hash them separately.
        lines = code.split('\n')[line - 1:line + body.count('\n')]
        found.setdefault(name, []).append((line, ' '.join(' '.join(lines).split())))
    return {name: (variants[0][0], hashlib.sha256('\n'.join(v[1] for v in variants).encode()).hexdigest()[:12])
            for name, variants in found.items()}


def keys(text):
    """{key: first line} for every string the data parser compares against."""
    code = clean(text)
    found = {}
    for match in KEY.finditer(code):
        key = match[1].strip(' =.{}')
        if key:
            found.setdefault(key, code.count('\n', 0, match.start()) + 1)
    return found


def extract(directory, parser):
    """Inventory items of one reference source directory."""
    items = []
    for path in sorted(Path(directory).glob('*.cpp')):
        text = path.read_text(encoding='latin-1')
        for name, (line, digest) in sorted(functions(text).items()):
            items.append(dict(kind='function', file=path.name, name=name, line=line, hash=digest))
        if path.name == parser:
            for name, line in sorted(keys(text).items()):
                items.append(dict(kind='key', file=path.name, name=name, line=line))
    return items


def item_id(reference, item):
    if item['kind'] == 'key':
        return f'{reference}:key:{item["name"]}'
    return f'{reference}:{item["file"]}:{item["name"]}'
