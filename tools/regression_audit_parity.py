"""Reference parity data for the master report (results of parity_map.py)."""
import json


def read(path):
    try:
        return json.loads(path.read_text())
    except (OSError, ValueError):
        return {}


def history(root):
    """Totals of this audit and earlier ones beside it, oldest first."""
    runs = {path.parent for path in root.parent.glob('audit-*/parity.json') if path.parent.name < root.name}
    out = []
    for run in [*sorted(runs), root]:
        for row in read(run / 'parity.json').get('references', []):
            out.append(dict(audit=run.name, **{k: row[k] for k in
                       ['ref', 'kind', 'total', 'reviewed', 'accounted', 'tested', 'missing']}))
    return out


def parity(root):
    """The page's parity section, or None when this audit did not run the check."""
    result = read(root / 'parity.json')
    return dict(result, history=history(root)) if result else None


def parity_findings(result):
    """Validation errors, and data keys the references read that nothing here mentions."""
    if not result:
        return []
    found = []
    if result['errors']:
        found.append(dict(id='parity/errors', severity='failure', source='derived',
                          title=f'Parity map: {len(result["errors"])} claim(s) no longer hold',
                          detail=result['errors'][:40], view=dict(tab='parity')))
    for row in result['references']:
        if row['kind'] != 'key':
            continue
        names = [i['name'] for i in result['items'] if i['ref'] == row['ref'] and i['kind'] == 'key'
                 and i['status'] == 'unreviewed' and not i['lead']]
        if names:
            found.append(dict(id=f'parity/keys/{row["ref"]}', severity='coverage', source='derived',
                              title=f'{row["label"]}: {len(names)} data keys have no match in the rewrite',
                              detail=[', '.join(names), 'Text search only; each needs review.'],
                              view=dict(tab='parity', ref=row['ref'], kind='key', status='no-match')))
    return found
