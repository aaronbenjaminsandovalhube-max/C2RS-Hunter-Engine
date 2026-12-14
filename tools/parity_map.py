#!/usr/bin/env python3
"""Reference parity map: how much of the original engines the rewrite accounts for.

Check:       parity_map.py check [--out parity.json]
Regenerate:  parity_map.py inventory   (needs the reference sources under source/)

source/parity/inventory.json lists what the references contain (generated, local only and
gitignored: it holds reference function names and line numbers, so it is never committed);
docs/parity/map.toml records what has been reviewed (edited by hand, tracked). Without the
inventory, as in CI, `check` skips the inventory comparison and validates the map alone.
"""
import argparse
import json
from pathlib import Path
import re
import sys
import tomllib

from parity_extract import REFERENCES, extract, item_id

REPO = Path(__file__).resolve().parents[1]
INVENTORY = 'source/parity/inventory.json'
MAP = 'docs/parity/map.toml'
STATUSES = ['unreviewed', 'ported', 'partial', 'diverged', 'replaced', 'missing', 'wont_port']
ACCOUNTED = {'ported', 'diverged', 'replaced', 'wont_port'}
NEEDS_NOTE = {'partial', 'diverged', 'replaced', 'wont_port'}
NEEDS_RUST = {'ported', 'partial', 'diverged'}
EVIDENCE = ['none', 'unit_test', 'scenario', 'compared_original']
RUST_ROOTS = ['pc-ver/crates', '3ds-ver/crates', 'wiiu-ver']
DEFINITION = r'\b(?:fn|struct|enum|const|static|mod|type|trait)\s+{}\b'


def rust_sources(repo):
    for root in RUST_ROOTS:
        base = repo / root
        for pattern in ['*.rs', '*.wgsl']:
            for path in base.rglob(pattern):
                parts = path.relative_to(base).parts
                if not any(part == 'target' or part.startswith('(') for part in parts):
                    yield path.read_text(errors='replace')


def generate(repo):
    """A fresh inventory of every reference whose sources are present."""
    return {name: extract(repo / ref['path'], ref['parser'])
            for name, ref in REFERENCES.items() if (repo / ref['path']).is_dir()}


def write_inventory(repo, inventory):
    path = repo / INVENTORY
    path.parent.mkdir(parents=True, exist_ok=True)
    # One item per line keeps reference updates reviewable.
    blocks = [f'"{name}": [\n' + ',\n'.join(json.dumps(item, sort_keys=True) for item in items) + '\n]'
              for name, items in sorted(inventory.items())]
    path.write_text('{\n' + ',\n'.join(blocks) + '\n}\n')


def entry_errors(repo, key, entry, item, definitions, scenarios):
    """Reasons one reviewed entry does not support its claim."""
    errors = []
    status, evidence = entry.get('status'), entry.get('evidence', 'none')
    if status not in STATUSES:
        return [f'{key}: unknown status {status!r}']
    if status in NEEDS_NOTE and not entry.get('note'):
        errors.append(f'{key}: {status} needs a note')
    if status in NEEDS_RUST and not entry.get('rust'):
        errors.append(f'{key}: {status} needs a rust link')
    if item and status in NEEDS_RUST and item['kind'] == 'function':
        if entry.get('hash') != item['hash']:
            errors.append(f'{key}: reference body is {item["hash"]}, reviewed {entry.get("hash")}; review again')
    for link in entry.get('rust', []):
        file, _, symbol = link.partition('::')
        path = repo / file
        if not path.is_file():
            errors.append(f'{key}: {file} does not exist')
        elif symbol and not re.search(DEFINITION.format(re.escape(symbol)), path.read_text(errors='replace')):
            errors.append(f'{key}: {symbol} is not defined in {file}')
    if evidence not in EVIDENCE:
        errors.append(f'{key}: unknown evidence {evidence!r}')
    elif evidence != 'none':
        tests = entry.get('tests', [])
        if not tests:
            errors.append(f'{key}: evidence {evidence} needs tests')
        for test in tests:
            found = (re.search(rf'\bfn\s+{re.escape(test)}\b', definitions) if evidence == 'unit_test'
                     else test in scenarios)
            if not found:
                errors.append(f'{key}: test {test} was not found')
    return errors


def map_only(repo, mapping):
    """Validation of the map alone, for a checkout without the local inventory (CI)."""
    notes = [f'{INVENTORY} not present: the inventory check was skipped; only {MAP} was validated '
             '(run parity_map.py inventory with the reference sources under source/)']
    code = '\n'.join(rust_sources(repo))
    scenarios = {p.stem for p in (repo / 'pc-ver/crates/c2-regress/scenarios').glob('*.toml')}
    errors, seen = [], set()
    for entry in mapping.get('item', []):
        if entry.get('id') in seen:
            errors.append(f'{entry.get("id")}: listed twice')
        seen.add(entry.get('id'))
        errors += entry_errors(repo, entry.get('id'), entry, None, code, scenarios)
    errors += file_rule_errors(mapping, None)
    return dict(errors=errors, notes=notes, references=[], items=[])


def file_rule_errors(mapping, used_files):
    """File rules must be replaced or wont_port with a note; with an inventory, each must match a function."""
    errors = []
    for entry in mapping.get('file', []):
        name, file = entry.get('ref'), entry.get('file')
        if used_files is not None and (name, file) not in used_files:
            errors.append(f'{name}:{file}: file rule matches no function')
        if entry.get('status') not in {'replaced', 'wont_port'} or not entry.get('note'):
            errors.append(f'{name}:{file}: a file rule must be replaced or wont_port, with a note')
    return errors


def evaluate(repo=REPO):
    """Every item with its status, per-reference totals and validation errors."""
    repo = Path(repo)
    errors, notes = [], []
    try:
        mapping = tomllib.loads((repo / MAP).read_text())
    except (OSError, ValueError) as exc:
        return dict(errors=[f'cannot read the parity map: {exc}'], notes=[], references=[], items=[])
    if not (repo / INVENTORY).is_file():
        return map_only(repo, mapping)
    try:
        inventory = json.loads((repo / INVENTORY).read_text())
    except (OSError, ValueError) as exc:
        return dict(errors=[f'cannot read the inventory: {exc}'], notes=[], references=[], items=[])

    fresh = generate(repo)
    for name in REFERENCES:
        if name not in fresh:
            notes.append(f'{name}: reference source not present; checked against the local inventory')
        elif fresh[name] != inventory.get(name):
            errors.append(f'{name}: inventory differs from the reference source; run parity_map.py inventory')

    code = '\n'.join(rust_sources(repo))
    words = set(re.findall(r'\b\w+\b', code))
    literals = '\n'.join(re.findall(r'"((?:\\.|[^"\\\n])*)"', code)).lower()
    scenarios = {p.stem for p in (repo / 'pc-ver/crates/c2-regress/scenarios').glob('*.toml')}

    whole_files = {(f.get('ref'), f.get('file')): f for f in mapping.get('file', [])}
    entries = {}
    for entry in mapping.get('item', []):
        if entry.get('id') in entries:
            errors.append(f'{entry.get("id")}: listed twice')
        entries[entry.get('id')] = entry
    items, seen, used_files = [], set(), set()
    for name, records in inventory.items():
        for record in records:
            key = item_id(name, record)
            seen.add(key)
            entry = entries.get(key)
            if entry:
                errors += entry_errors(repo, key, entry, record, code, scenarios)
            elif record['kind'] == 'function' and (name, record['file']) in whole_files:
                used_files.add((name, record['file']))
                entry = whole_files[name, record['file']]
            entry = entry or {}
            # A lead only says the name occurs somewhere; it never changes a status.
            lead = (record['name'] in words if record['kind'] == 'function'
                    else record['name'].lower() in literals)
            items.append(dict(id=key, ref=name, kind=record['kind'], file=record['file'],
                              name=record['name'], line=record['line'], lead=lead,
                              status=entry.get('status', 'unreviewed'),
                              evidence=entry.get('evidence', 'none'), note=entry.get('note', '')))
    errors += [f'{key}: not in the inventory' for key in entries if key not in seen]
    errors += file_rule_errors(mapping, used_files)
    return dict(errors=errors, notes=notes, references=summarize(items), items=items)


def totals(items):
    reviewed = [i for i in items if i['status'] != 'unreviewed']
    return dict(total=len(items), reviewed=len(reviewed),
                accounted=sum(i['status'] in ACCOUNTED for i in items),
                tested=sum(i['status'] in NEEDS_RUST and i['evidence'] != 'none' for i in items),
                missing=sum(i['status'] == 'missing' for i in items),
                unreviewed_with_lead=sum(i['status'] == 'unreviewed' and i['lead'] for i in items),
                unreviewed_without_lead=sum(i['status'] == 'unreviewed' and not i['lead'] for i in items))


def summarize(items):
    out = []
    for name, ref in REFERENCES.items():
        for kind in ['function', 'key']:
            subset = [i for i in items if i['ref'] == name and i['kind'] == kind]
            if not subset:
                continue
            files = {}
            for item in subset:
                files.setdefault(item['file'], []).append(item)
            out.append(dict(ref=name, label=ref['label'], kind=kind, **totals(subset),
                            files=[dict(file=file, **totals(group)) for file, group in sorted(files.items())]))
    return out


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('command', choices=['check', 'inventory'])
    parser.add_argument('--out', type=Path, help='write the full results as JSON')
    args = parser.parse_args()
    if args.command == 'inventory':
        inventory = generate(REPO)
        absent = sorted(set(REFERENCES) - set(inventory))
        if absent:
            print('Reference source not present: ' + ', '.join(absent), file=sys.stderr)
            return 1
        write_inventory(REPO, inventory)
        print(f'Wrote {INVENTORY}: ' + ', '.join(f'{n} {len(i)} items' for n, i in inventory.items()))
        return 0
    result = evaluate(REPO)
    if args.out:
        args.out.write_text(json.dumps(result, separators=(',', ':')) + '\n')
    for row in result['references']:
        print(f'{row["ref"]:4} {row["kind"]:8} {row["total"]:4} total  {row["accounted"]:4} accounted for  '
              f'{row["tested"]:4} tested  {row["missing"]:4} missing  '
              f'{row["unreviewed_without_lead"]:4} unreviewed with no match in our code')
    for note in result['notes']:
        print('note: ' + note)
    for error in result['errors']:
        print('error: ' + error)
    return 1 if result['errors'] else 0


if __name__ == '__main__':
    raise SystemExit(main())
