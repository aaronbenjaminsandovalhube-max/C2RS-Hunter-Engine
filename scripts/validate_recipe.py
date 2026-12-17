#!/usr/bin/env python3
"""Validate C2RS recipe files (docs/RECIPES.md). Standard library only.

Usage:
  validate_recipe.py FILE...                    lint recipe files (CI mode)
  validate_recipe.py --base FILE...             lint bases/<id>.toml hash lists
  validate_recipe.py --issue-body FILE          check a submission issue body
      [--recipes-dir DIR]                       committed recipes, for duplicate ids
  validate_recipe.py ... --markdown             print a Markdown report
  validate_recipe.py ... --json OUT             also write {"ok": bool, ...}

Exit status: 0 no errors, 1 errors. Warnings never fail the run.
Every entry needs `credit` and an https:// `url` (own-APK entries use `url = "none: ..."`).

Checks mirror what the Rust loader refuses (errors) or only reports
(warnings). The linter does not replace `c2-pc recipe verify`, which needs
the downloads. There is no recipe migration tool: a recipe whose declared
`schema` is lower than the features it uses still loads, so that is a
warning with the schema to write, never an automatic rewrite.
"""
import argparse
import json
import re
import sys
import tomllib
from pathlib import Path

# The newest format the current build reads (pc-ver/crates/c2-mods/src/recipe/schema.rs,
# SCHEMA). tools/test_recipe_lint.py keeps this equal to the Rust constant.
CURRENT_SCHEMA = 3

HASH = re.compile(r"^sha256:[0-9a-fA-F]{64}$")
ZERO_HASH = "sha256:" + "0" * 64
ID_SUBMISSION = re.compile(r"^[a-z0-9][a-z0-9._-]{0,63}$")
MARKER = "<!-- c2rs-recipe-validator -->"
MAX_BYTES = 256 * 1024
MAX_LINE = 2000

TOP_KEYS = {"recipe", "mods", "overlays", "standalones", "combine", "load_order",
            "resolve", "patches", "variants", "settings", "missions"}
RECIPE_KEYS = {"id", "name", "version", "schema", "base", "skip"}
ENTRY_KEYS = {"id", "credit", "url", "folder", "loose", "files", "skip"}
SETTINGS_KEYS = {"menu", "offer_survival", "enable_multiplayer", "mobile_card_layout", "three_ds_target",
                 "ice_age_title", "advanced_dhc_ui", "pictures", "tuning", "balance",
                 "weapon_restrictions", "hands", "rules", "predation", "flee",
                 "behavior", "hunt", "dhc", "world", "species"}
# Bases of stock games with no download page (retail or own-APK installs): credit and url optional.
STOCK_BASES = {"c2-vanilla", "ice-age", "dinosaur-hunter-apk", "ice-age-apk"}
ENTRY_TABLES = ("mods", "overlays", "standalones")


class Report:
    def __init__(self):
        self.errors, self.warnings = [], []

    def err(self, msg):
        self.errors.append(msg)

    def warn(self, msg):
        self.warnings.append(msg)


def needed_schema(d):
    """Oldest schema holding the content, as Recipe::needed_schema computes it."""
    s = d.get("settings", {})
    locks = s.get("rules", {}).get("locks", {})
    if locks.get("blood") is not None or locks.get("death_animation") is not None:
        return 3
    sp = s.get("species", {})
    if any(sp.get(k) for k in ("score", "rarity", "link", "merge", "skin")):
        return 2
    return 1


def check_hashes(r, label, files, submission):
    if not isinstance(files, dict) or not files:
        r.err(f"{label}: `files` is missing or empty (an entry with no files installs nothing)")
        return
    for path, h in files.items():
        if not isinstance(h, str) or not HASH.match(h):
            r.err(f"{label}: `{path}` hash must be `sha256:` plus 64 hex digits")
        elif h == ZERO_HASH:
            (r.err if submission else r.warn)(f"{label}: `{path}` has the all-zero placeholder hash")
        if path.startswith("/") or ".." in path.split("/") or "\\" in path or ":" in path:
            r.err(f"{label}: `{path}` must be a relative path with `/` separators")


def is_placeholder(v):
    return not isinstance(v, str) or not v.strip() or "to fill in" in v.lower()


def check_credit_url(r, label, e, what, where="recipe"):
    """Credit and a download link are mandatory, in committed recipes and submissions alike.

    The one exception is an own-APK entry (`url` starting `none:`), which has no page."""
    url = e.get("url")
    if isinstance(url, str) and url.strip().lower().startswith("none:"):
        if is_placeholder(e.get("credit")):
            r.err(f"{label}: `credit` is missing; an own-APK entry (`url = \"none: ...\"`) still needs a short credit such as the game's publisher")
        return
    if is_placeholder(e.get("credit")):
        r.err(f"{label}: `credit` is missing or a placeholder; set `credit = \"Author name\"` for entry `{what}`")
    if is_placeholder(url):
        r.err(f"{label}: `url` is missing or a placeholder; set `url = \"https://...\"` to the download page of `{what}`")
    elif not url.startswith(("https://", "http://")):
        r.err(f"{label}: `url` must start with https:// (or http://); fix `url` of `{what}`, or use `none: ...` only for an entry made from your own APK")


def check_recipe(text, r, submission=False, known_ids=()):
    if submission and len(text.encode()) > MAX_BYTES:
        r.err(f"file is larger than {MAX_BYTES // 1024} KiB: recipes hold hashes and links, not game content")
        return
    if "\x00" in text or any(len(ln) > MAX_LINE for ln in text.splitlines()):
        r.err("contains binary data or a very long line: a recipe must never carry game or mod file content")
        return
    try:
        d = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        r.err(f"TOML parse error: {e}")
        return
    for k in sorted(set(d) - TOP_KEYS):
        r.warn(f"unknown top-level key or table `{k}` (the loader ignores it)")
    if "missions" in d:
        r.warn("top-level `[missions]` is reserved and ignored; write `[[settings.world.missions]]`")
    rec = d.get("recipe")
    if not isinstance(rec, dict):
        r.err("missing `[recipe]` table")
        return
    for k in sorted(set(rec) - RECIPE_KEYS):
        r.warn(f"unknown key `recipe.{k}`")
    rid = rec.get("id")
    if not isinstance(rid, str) or not rid:
        r.err("`[recipe] id` is required (saves are kept under it)")
    elif len(rid.encode()) > 100:
        r.err("`[recipe] id` is longer than 100 bytes")
    elif submission and not ID_SUBMISSION.match(rid):
        r.err("`[recipe] id` must be lowercase letters, digits, `.`, `_` or `-`, start with a letter or digit, max 64 characters")
    elif submission and rid in known_ids:
        r.err(f"`[recipe] id` `{rid}` is already used by a committed recipe; choose another")
    if not isinstance(rec.get("name"), str) or not rec.get("name", "").strip():
        r.err("`[recipe] name` is required")
    ver = rec.get("version")
    if ver is None:
        (r.err if submission else r.warn)("`[recipe] version` is missing")
    elif not isinstance(ver, str):
        r.err('`[recipe] version` must be a string: write `version = "1"` (the loader refuses a number)')
    base = rec.get("base")
    if base is None:
        (r.err if submission else r.warn)("`[recipe] base` is missing (use e.g. `c2-vanilla`; empty allows any game)")
    elif not isinstance(base, str):
        r.err("`[recipe] base` must be a string")
    schema = rec.get("schema")
    if schema is not None:
        if not isinstance(schema, int) or isinstance(schema, bool) or schema == 0 or schema > CURRENT_SCHEMA:
            r.err(f"`[recipe] schema = {schema!r}` is not readable: 1 to {CURRENT_SCHEMA} are supported")
        else:
            need = needed_schema(d)
            if schema < need:
                r.warn(f"declares `schema = {schema}` but uses features of schema {need}; "
                       f"write `schema = {need}` (older launchers drop what they do not know on save)")
    seen = set()
    for table in ENTRY_TABLES:
        for i, e in enumerate(d.get(table, [])):
            label = f"`[[{table}]]` #{i + 1}"
            if not isinstance(e, dict):
                r.err(f"{label} is not a table")
                continue
            eid = e.get("id")
            if not isinstance(eid, str) or not eid.strip():
                r.err(f"{label} needs a non-empty `id`")
            else:
                label = f"`[[{table}]]` `{eid}`"
                if eid.lower() in seen:
                    r.err(f"{label}: id is used by more than one entry (case ignored)")
                seen.add(eid.lower())
            for k in sorted(set(e) - ENTRY_KEYS):
                r.warn(f"{label}: unknown key `{k}`")
            check_credit_url(r, label, e, f"{eid or label}")
            check_hashes(r, label, e.get("files"), submission)
    lo = d.get("load_order", {}).get("order")
    if lo:
        ids = {i.lower() for i in seen}
        for m in d.get("mods", []):
            mid = str(m.get("id", "")).lower()
            if mid and mid not in {x.lower() for x in lo}:
                r.err(f"`load_order` is missing `{m.get('id')}` (once non-empty it must list every add-on)")
        for x in lo:
            if x.lower() not in ids:
                r.err(f"`load_order` names unknown add-on `{x}`")
    for k in sorted(set(d.get("settings", {})) - SETTINGS_KEYS):
        r.warn(f"unknown key or table `settings.{k}`")


def check_base(text, r):
    try:
        d = tomllib.loads(text)
    except tomllib.TOMLDecodeError as e:
        r.err(f"TOML parse error: {e}")
        return
    b = d.get("base")
    if not isinstance(b, dict) or not b.get("id"):
        r.err("missing `[base] id`")
    if isinstance(b, dict) and b.get("id") and b["id"] not in STOCK_BASES:
        check_credit_url(r, f"`[base]` `{b['id']}`", b, b["id"], "base")
    files = d.get("files", {})
    if not files and not (isinstance(b, dict) and b.get("apk")):
        r.err("a base needs `[files]` or `apk`")
    if files:
        check_hashes(r, "`[files]`", files, False)


def extract_toml(body, field="recipe.toml Contents"):
    """The fenced block under the issue form's field heading, or None."""
    body = body.replace("\r\n", "\n")
    m = re.search(r"^###\s+" + re.escape(field) + r"\s*$", body, re.M)
    section = body[m.end():] if m else body
    if m:
        nxt = re.search(r"^###\s", section, re.M)
        # A recipe may contain `### ` inside the fence; cut after the fence instead.
        fence = re.search(r"^(`{3,}|~{3,})[^\n]*\n(.*?)\n\1[ \t]*$", section, re.M | re.S)
        if fence:
            return fence.group(2)
        section = section[:nxt.start()] if nxt else section
    else:
        fence = re.search(r"^(`{3,}|~{3,})[^\n]*\n(.*?)\n\1[ \t]*$", section, re.M | re.S)
        if fence:
            return fence.group(2)
    text = section.strip()
    return None if text in ("", "_No response_") else text


def committed_ids(recipes_dir):
    ids = set()
    for p in sorted(Path(recipes_dir).glob("*.toml")):
        try:
            rid = tomllib.loads(p.read_text(encoding="utf-8")).get("recipe", {}).get("id")
        except (tomllib.TOMLDecodeError, OSError):
            continue
        if isinstance(rid, str):
            ids.add(rid)
    return ids


def render(results, submission):
    def clean(m):
        # Messages quote the submitter's own text: no @mentions from a bot comment.
        return m.replace("@", "@\u200b")
    lines = [MARKER if submission else "", ""]
    for name, r in results:
        status = "FAIL" if r.errors else "ok"
        lines.append(f"**{clean(name)}**: {status} ({len(r.errors)} errors, {len(r.warnings)} warnings)")
        lines += [f"- Error: {clean(m)}" for m in r.errors]
        lines += [f"- Warning: {clean(m)}" for m in r.warnings]
        lines.append("")
    return "\n".join(lines).strip() + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("files", nargs="*")
    ap.add_argument("--base", action="store_true", help="files are bases/<id>.toml hash lists")
    ap.add_argument("--issue-body", metavar="FILE", help="issue body text file")
    ap.add_argument("--recipes-dir", default=None, help="committed recipes (duplicate ids)")
    ap.add_argument("--markdown", action="store_true")
    ap.add_argument("--json", metavar="OUT")
    a = ap.parse_args()
    results, submission = [], bool(a.issue_body)
    if a.issue_body:
        r = Report()
        body = Path(a.issue_body).read_text(encoding="utf-8", errors="replace")
        text = extract_toml(body)
        if not text:
            r.err("no recipe found: paste the whole file into the `recipe.toml Contents` field")
        else:
            ids = committed_ids(a.recipes_dir) if a.recipes_dir else ()
            check_recipe(text, r, submission=True, known_ids=ids)
        results.append(("Submission", r))
    for f in a.files:
        r = Report()
        try:
            text = Path(f).read_text(encoding="utf-8")
        except (OSError, UnicodeDecodeError) as e:
            r.err(f"cannot read: {e}")
        else:
            if a.base:
                check_base(text, r)
            else:
                check_recipe(text, r)
        results.append((f, r))
    if not results:
        ap.error("nothing to check")
    ok = not any(r.errors for _, r in results)
    if a.markdown or submission:
        sys.stdout.write(render(results, submission))
    else:
        for name, r in results:
            for m in r.errors:
                print(f"{name}: error: {m}")
            for m in r.warnings:
                print(f"{name}: warning: {m}")
        n = sum(len(r.errors) for _, r in results)
        w = sum(len(r.warnings) for _, r in results)
        print(f"{len(results)} files checked: {n} errors, {w} warnings")
    if a.json:
        Path(a.json).write_text(json.dumps({
            "ok": ok, "errors": sum(len(r.errors) for _, r in results),
            "warnings": sum(len(r.warnings) for _, r in results)}))
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
