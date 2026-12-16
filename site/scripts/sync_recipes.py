#!/usr/bin/env python3
"""Generate the Zola recipe pages from the recipes committed in git.

Only top-level `recipes/*.toml` files present in HEAD are used (never
`recipes/bases/`, never untracked or locally modified files), and their HEAD
content is read with `git show`, so local test edits cannot leak into the site.

Output (all gitignored, produced by CI; see site/README.md):
  site/content/recipes/_index.md           directory page with the statistics
  site/content/recipes/<slug>/index.md     page front matter
  site/content/recipes/<slug>/recipe.toml  HEAD copy served by the Download button

The user-supplied cover.webp and step-N.webp in each bundle are only read,
never written or deleted.

Run from anywhere:  python3 site/scripts/sync_recipes.py
"""
import html
import re
import subprocess
import tomllib
from pathlib import Path

SITE = Path(__file__).resolve().parents[1]
REPO = SITE.parent
CONTENT = SITE / "content" / "recipes"

BASE_NOTES = {
    "c2-vanilla": "your own Carnivores 2 install (the folder that contains HUNTDAT)",
    "ice-age": "your own Carnivores: Ice Age install",
    "dinosaur-hunter-apk": "your own Carnivores: Dinosaur Hunter Android APK (never shared)",
    "ice-age-apk": "your own Carnivores: Ice Age Android APK (never shared)",
    "anachronous": "the Carnivores Anachronous standalone download",
    "carnivores-triassic": "the Carnivores Triassic standalone download",
    "fallen-kings": "the Carnivores Fallen Kings standalone download",
    "jphl": "the JPHL Special Edition standalone download",
    "triassic-mee": "the Triassic MEE standalone download",
}

# Short display names for cards and headings, keyed by recipe file stem (without the
# -everything-free suffix). The full [recipe] name stays on the recipe page and in the TOML.
# A recipe not listed here shows its own name, minus the "everything free" suffix.
DISPLAY_NAMES = {
    "c2-all-in-one": "C2 All-in-One Modpack",
    "c2-everything": "C2 Tested Add-ons Modpack",
    "c2-mee-addons": "C2 Modder's Edition Add-ons",
    "genesis-20-mobile": "Carnivores Genesis Mobile",
}
FREE_SUFFIX = re.compile(r"\s*(?:[-–—]\s*everything free|\(everything free\))\s*$", re.I)


def display_name(stem: str, name: str) -> str:
    base = stem.removesuffix("-everything-free")
    return DISPLAY_NAMES.get(base) or FREE_SUFFIX.sub("", name).strip() or name


def blurb(description: str, name: str) -> str:
    """The description without a leading "<recipe name>: " (cards already show the name)."""
    plain = FREE_SUFFIX.sub("", name).strip()
    for prefix in (name, plain):
        if prefix and description.lower().startswith(prefix.lower() + ":"):
            rest = description[len(prefix) + 1:].strip()
            return rest[:1].upper() + rest[1:] if rest else description
    return description


# Settings keys shown on the "Advanced Features" tab.
# Support per platform: yes / partial / no / docs ("see docs": not stated clearly).
# Sources: README (features, status; the source of truth), docs/3DS.md, docs/WIIU.md, docs/MODDING.md.
FEATURES = {
    "predation": ("Advanced Dinosaur Behavior and AI (predation)",
                  "Carnivores hunt herbivores. Experimental everywhere; tested on PC; may lag on 3DS, Wii U and Android.",
                  "yes", "partial", "partial", "partial"),
    "offer_survival": ("Survival mode offered",
                       "Survival waves in the hunt menu. Experimental on Wii U.",
                       "yes", "partial", "yes", "yes"),
    "species": ("Species registry and skins",
                "Registry skin placements, menu identity and recipe variant cards. Consoles read a cooked registry: variant cards cook as links and the Field Guide's skin sets are not cooked.",
                "yes", "partial", "partial", "yes"),
    "balance": ("Everything-free economy",
                "Every menu price in [settings.balance] is 0 (areas, animals, weapons).",
                "yes", "docs", "yes", "yes"),
    "mobile_import": ("Mobile-game animals",
                      "Animals and classic survival imported from your own APK. Wii U support is not documented.",
                      "yes", "docs", "yes", "yes"),
    "advanced_dhc_ui": ("Advanced DHC OS UI",
                        "Preparation screen for hunt setup with Worlds (map groups). PC and Android only.",
                        "yes", "no", "no", "yes"),
}
APK_MOD_IDS = {"dinosaur-hunter", "ice-age", "titanis"}

# Bases that are the original or mobile games: no mod credit applies.
ORIGINAL_BASES = {"c2-vanilla", "ice-age", "dinosaur-hunter-apk", "ice-age-apk"}

KIND_RANK = {"prepare": 0, "verify": 1, "build": 2, "play": 3, "other": 4, "cook": 5}


def ts(s) -> str:
    return '"' + str(s).replace("\\", "\\\\").replace('"', '\\"') + '"'


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=REPO, check=True, capture_output=True,
                          text=True, encoding="utf-8").stdout


def committed_recipes() -> dict[str, str]:
    """{filename: HEAD content} for top-level recipes/*.toml in HEAD."""
    names = git("ls-tree", "--name-only", "HEAD", "recipes/").splitlines()
    out = {}
    for n in sorted(names):
        p = Path(n)
        if p.suffix == ".toml" and p.parent.name == "recipes":
            out[p.name] = git("show", f"HEAD:{n}")
    return out


def base_game(base: str, links: list[dict], name: str = "") -> dict | None:
    """Credit and download page of a standalone base game, or None for original/mobile bases."""
    if base in ORIGINAL_BASES:
        return None
    info = {"id": base, "name": name or base, "credit": "", "url": ""}
    try:
        # Base metadata (credit, url) comes from the working tree so local edits show
        # before a commit; CI checkouts equal HEAD. Hashes are never read here.
        bf = REPO / "recipes" / "bases" / f"{base}.toml"
        b = tomllib.loads(bf.read_text(encoding="utf-8")).get("base", {})
        info["credit"] = b.get("credit", "")
        info["url"] = b.get("url", "")
    except (OSError, tomllib.TOMLDecodeError):
        pass
    for link in links:  # header: "Download: url (Author)"
        if link["label"] == "Download page":
            info["url"] = info["url"] or link["url"]
            info["credit"] = info["credit"] or link.get("author", "")
    return info


def header_lines(raw: str) -> list[str]:
    out = []
    for line in raw.splitlines():
        if not line.startswith("#"):
            break
        out.append(line[1:].rstrip())
    return [ln[1:] if ln.startswith(" ") else ln for ln in out]


def describe(lines: list[str], free: bool) -> str:
    lines = list(lines)
    if free and lines and lines[0].lower().startswith("everything free"):
        lines = lines[1:]
    para = []
    for ln in lines:
        if not ln.strip():
            if para:
                break
            continue
        para.append(ln.strip())
    text = " ".join(para)
    m = re.match(r"(.{30,}?[.!?])(\s|$)", text)
    if m:
        text = m.group(1)
    elif len(text) > 220:
        text = text[:220].rsplit(" ", 1)[0] + "..."
    return text.rstrip(":")


def classify(cmd: str) -> str:
    if cmd.startswith("c2-cook"):
        return "cook"
    if re.match(r"c2-pc play\b", cmd):
        return "play"
    if re.match(r"c2-pc recipe verify\b", cmd):
        return "verify"
    if re.match(r"c2-pc recipe build\b", cmd):
        return "build"
    if re.match(r"c2-pc mobile(-base)?\b", cmd):
        return "prepare"
    return "other"


def clean_command(cmd: str, file: str, stem: str) -> str:
    cmd = re.sub(r"\s{2,}", " ", cmd.strip())
    cmd = cmd.replace("THIS.toml", file)
    cmd = re.sub(r"(?:\.\./)?recipes/(?=[\w-]+\.toml)", "", cmd)
    cmd = cmd.replace("<install>", stem)
    cmd = re.sub(r"(--base|play) \.\./source/c2-original", r"\1 C2", cmd)
    return cmd


def platform_of(cmd: str) -> str:
    return "3ds" if cmd.startswith("c2-cook") else "pc"


def parse_commands(lines: list[str], file: str, stem: str) -> list[dict]:
    cmds, variables = [], {}
    for ln in lines:
        s = ln.strip()
        m = re.match(r"([A-Z][A-Z0-9_]*)=", s)
        if m:
            variables[m.group(1)] = s
        elif re.match(r"c2-(pc|cook|3ds)\b", s):
            c = clean_command(s, file, stem)
            cmds.append({"kind": classify(c), "text": c, "platform": platform_of(c)})
    cmds.sort(key=lambda c: KIND_RANK[c["kind"]])
    used = [v for name, v in variables.items()
            if any(f"${name}" in c["text"] or f"${{{name}}}" in c["text"] for c in cmds)]
    out = []
    for plat in ("pc", "3ds"):
        mine = [c for c in cmds if c["platform"] == plat]
        out += [{"kind": "env", "text": v, "platform": plat} for v in used
                if any(f"${n}" in c["text"] or f"${{{n}}}" in c["text"]
                       for n, vv in variables.items() if vv == v for c in mine)]
        out += mine
    return out


def header_links(lines: list[str]) -> list[dict]:
    links = []
    for ln in lines:
        m = re.match(r"([^:]{3,60}): (https?://\S+)", ln.strip())
        if m:
            label = "Download page" if m.group(1) == "Download" else m.group(1)
            author = re.search(r"\(([^)]+)\)\s*$", ln.strip())
            links.append({"label": label, "url": m.group(2),
                          "author": author.group(1) if author else ""})
    return links


def parse(file: str, raw: str) -> dict:
    d = tomllib.loads(raw)
    stem = file[:-5]
    free = stem.endswith("-everything-free")
    head = header_lines(raw)
    links = header_links(head)
    recipe = d.get("recipe", {})
    settings = d.get("settings", {})
    components = []
    for kind, key in (("Add-on", "mods"), ("Overlay", "overlays"), ("Standalone", "standalones")):
        for m in d.get(key, []):
            own_apk = not str(m.get("url", "")).startswith("http")
            components.append({
                "kind": "Own APK" if own_apk and kind == "Add-on" else kind,
                "id": m.get("id", "?"),
                "credit": m.get("credit", "?"),
                "url": m.get("url", "") if str(m.get("url", "")).startswith("http") else "",
                "files": len(m.get("files", {})),
            })
    kinds = [c["kind"] for c in components]
    if "Add-on" in kinds:
        category = "Community Mods"
    elif "Overlay" in kinds or "Standalone" in kinds:
        category = "Combined Games"
    elif "Own APK" in kinds:
        category = "Mobile Imports"
    else:
        category = "Standalone Base"
    feats = []
    for key, (name, note, pc, wiiu, n3ds, android) in FEATURES.items():
        if key == "mobile_import":
            present = any(m.get("id") in APK_MOD_IDS for m in d.get("mods", []))
        elif key == "advanced_dhc_ui":
            present = bool(settings.get("rules", {}).get("advanced_dhc_ui"))
        else:
            present = key in settings
        if present:
            feats.append({"name": name, "note": note, "pc": pc, "wiiu": wiiu, "n3ds": n3ds, "android": android})
    return {
        "stem": stem, "file": file, "raw": raw, "free": free,
        "name": recipe.get("name", stem), "base": recipe.get("base", "?"),
        "schema": recipe.get("schema", d.get("schema", "")),
        "components": components, "category": category,
        "counts": {k: sum(1 for c in components if c["kind"] == v)
                   for k, v in (("addons", "Add-on"), ("overlays", "Overlay"),
                                ("standalones", "Standalone"), ("apk", "Own APK"))},
        "file_count": sum(c["files"] for c in components),
        "commands": parse_commands(head, file, stem),
        "links": links,
        "base_game": base_game(recipe.get("base", "?"), links, recipe.get("name", stem) if not components else ""),
        "description": describe(head, free),
        "features": feats,
        "hands_tweaked": "hands" in settings,
    }


def theme_for(stem: str) -> str:
    if "ice-age" in stem:
        return "arctic"
    if "fallen-kings" in stem:
        return "volcanic"
    if "android" in stem or "apk" in stem:
        return "radar"
    return "jungle"


def code(cmds: list[str]) -> str:
    return "<br>".join(f"<code>{html.escape(c)}</code>" for c in cmds)


def link(url: str, label: str) -> str:
    return (f'<a href="{html.escape(url)}" target="_blank" rel="noopener noreferrer">'
            f'{html.escape(label)}</a>')


def build_steps(r: dict) -> list[tuple[str, str, str]]:
    """The five install steps, launcher first. Step N uses photo step-N.webp if present."""
    n = r["counts"]
    note = BASE_NOTES.get(r["base"], f"the game data for the '{r['base']}' base")
    bg = r["base_game"]
    apk_base = r["base"].endswith("apk")

    s1 = f"Get the base game: {note}."
    seen = set()
    if bg and bg["url"]:
        who = f" by {html.escape(bg['credit'])}" if bg["credit"] else ""
        s1 += f" Download it from {link(bg['url'], 'its download page')}{who}, then unpack it."
        seen.add(bg["url"])
    for lk in r["links"]:
        if lk["url"] not in seen:
            s1 += f" Also needed: {link(lk['url'], lk['label'])}."
            seen.add(lk["url"])
    if apk_base:
        s1 += " The launcher builds the game from the APK in step 3; the APK is never shared."

    parts = []
    for key, one, many in (("addons", "add-on", "add-ons"), ("overlays", "overlay", "overlays"),
                           ("standalones", "standalone game", "standalone games")):
        if n[key]:
            parts.append(f"{n[key]} {one if n[key] == 1 else many}")
    if parts:
        s2 = ("Download " + ", ".join(parts) + " from the pages listed under Mods &amp; Credits. "
              "Unpack each into its own folder, all inside one downloads folder. "
              "Nothing is redistributed here: the recipe pins credits, pages and hashes only.")
    elif n["apk"]:
        s2 = ("No other downloads: the extra animals are made from your own APK "
              "(never shared) when you import the recipe.")
    else:
        s2 = "No add-ons to gather: this recipe runs the base game on its own."

    base_page = ("press <b>Build from my APK...</b> and choose your APK" if apk_base
                 else "press <b>Choose game folder...</b> and pick the base game folder")
    s3 = (f"Download the launcher from the latest release and open it. Press <b>Import recipe...</b> "
          f"and pick the downloaded <code>{html.escape(r['file'])}</code>. Open the new instance's "
          f"<b>Edit</b>; on the <b>Base game</b> page {base_page}"
          + ("" if not parts else
             ", then on the <b>Add-ons</b> page add the folders you unpacked (<b>Add folders...</b>, or drop them on the window)")
          + ". There is no separate verify button: the launcher checks the files against the recipe's SHA-256 hashes when you press Play, "
          "and lists anything missing with its download page; <b>Fix missing</b> searches the folders "
          "set in Settings.")

    s4 = ("Press <b>Play</b> on the instance's box. The launcher checks the downloads and the base game, "
          "builds the combined game and starts it.")

    s5 = ("Optional. In the launcher press <b>Build</b> on the instance's box, pick a platform and follow the "
          "instructions. Pick a platform below to see what you need to install.")
    return [
        ("Get the base game", s1, "base"),
        ("Gather the downloads", s2, "downloads"),
        ("Import the recipe in the launcher", s3, "import"),
        ("Play", s4, "play"),
        ("Build for Android, Wii U or 3DS", s5, "build"),
    ]


def build_page(r: dict, sibling: str, weight: int) -> str:
    slug = r["stem"]
    bundle = CONTENT / slug
    cover = "cover.webp" if (bundle / "cover.webp").exists() else ""
    n = r["counts"]
    total = len(r["components"])
    fm = ["+++\n",
          f"title = {ts(r['name'])}\n",
          f"description = {ts(r['description'])}\n",
          'template = "recipe.html"\n',
          f"weight = {weight}\n\n",
          "[extra]\n",
          f"file = {ts(r['file'])}\n",
          f"category = {ts(r['category'])}\n",
          f"base = {ts(r['base'])}\n",
          f"schema = {ts(r['schema'])}\n",
          f"description = {ts(r['description'])}\n",
          f"display = {ts(display_name(slug, r['name']))}\n",
          f"blurb = {ts(blurb(r['description'], r['name']))}\n",
          f"free = {'true' if r['free'] else 'false'}\n",
          f"sibling = {ts(sibling)}\n",
          f"theme = {ts(theme_for(slug))}\n",
          f"mod_count = {total}\n",
          f"addons = {n['addons']}\n",
          f"overlays = {n['overlays']}\n",
          f"standalones = {n['standalones']}\n",
          f"apk_imports = {n['apk']}\n",
          f"file_count = {r['file_count']}\n",
          f"cli_pc = {'true' if any(c['platform'] == 'pc' for c in r['commands']) else 'false'}\n",
          f"cli_3ds = {'true' if any(c['platform'] == '3ds' for c in r['commands']) else 'false'}\n",
          f"hands_tweaked = {'true' if r['hands_tweaked'] else 'false'}\n",
          f"cover = {ts(cover)}\n",
          f"search = {ts(' '.join([slug, r['name'], r['base']] + [c['id'] + ' ' + c['credit'] for c in r['components']]).lower())}\n\n"]
    bg = r["base_game"]
    if bg:
        fm.append("[extra.base_game]\n"
                  f"id = {ts(bg['id'])}\nname = {ts(bg['name'])}\ncredit = {ts(bg['credit'])}\nurl = {ts(bg['url'])}\n\n")
    for c in r["components"]:
        fm.append("[[extra.mods]]\n"
                  f"kind = {ts(c['kind'])}\nid = {ts(c['id'])}\ncredit = {ts(c['credit'])}\n"
                  f"url = {ts(c['url'])}\nfiles = {c['files']}\n\n")
    for f in r["features"]:
        fm.append("[[extra.advanced_features]]\n"
                  f"name = {ts(f['name'])}\nnote = {ts(f['note'])}\n"
                  f"pc = {ts(f['pc'])}\nwiiu = {ts(f['wiiu'])}\nn3ds = {ts(f['n3ds'])}\nandroid = {ts(f['android'])}\n\n")
    for c in r["commands"]:
        fm.append(f"[[extra.commands]]\nkind = {ts(c['kind'])}\nplatform = {ts(c['platform'])}\ntext = {ts(c['text'])}\n\n")
    for i, (title, text, visual) in enumerate(build_steps(r)):
        name = f"step-{i + 1}.webp"
        photo = name if (bundle / name).exists() else ""
        fm.append("[[extra.steps]]\n"
                  f"title = {ts(title)}\ntext = {ts(text)}\nvisual = {ts(visual)}\nphoto = {ts(photo)}\n\n")
    fm.append("+++\n")
    return "".join(fm)


def main() -> None:
    raws = committed_recipes()
    if not raws:
        raise SystemExit("no committed recipes/*.toml found in HEAD")
    parsed = [parse(f, raw) for f, raw in raws.items()]
    stems = {r["stem"] for r in parsed}

    for i, r in enumerate(parsed):
        base = r["stem"].removesuffix("-everything-free")
        sib = base if r["free"] else base + "-everything-free"
        sibling = sib if sib in stems else ""
        bundle = CONTENT / r["stem"]
        bundle.mkdir(parents=True, exist_ok=True)
        (bundle / "index.md").write_text(build_page(r, sibling, i), encoding="utf-8")
        (bundle / "recipe.toml").write_text(r["raw"], encoding="utf-8")

    # Remove only generated files of recipes that are no longer committed.
    for d in CONTENT.iterdir():
        if d.is_dir() and d.name not in stems:
            for name in ("index.md", "recipe.toml"):
                (d / name).unlink(missing_ok=True)
            if not any(d.iterdir()):
                d.rmdir()

    components = {}
    for r in parsed:
        for c in r["components"]:
            components[c["url"] or "own-apk:" + c["id"]] = c
    stats = {
        "recipe_count": len(parsed),
        "distinct_mods": len(components),
        "hashed_entries": sum(r["file_count"] for r in parsed),
        "authors": len({c["credit"] for c in components.values() if c["url"]}),
        "standalone": sum(1 for r in parsed if r["category"] == "Standalone Base"),
        "combined": sum(1 for r in parsed if r["category"] == "Combined Games"),
        "modded": sum(1 for r in parsed if r["category"] == "Community Mods"),
    }
    (CONTENT / "_index.md").write_text(
        '+++\ntitle = "Recipe Directory"\ntemplate = "recipes.html"\nsort_by = "weight"\n\n[extra]\n'
        + "".join(f"{k} = {v}\n" for k, v in stats.items())
        + f"categories = [{', '.join(ts(c) for c in sorted({r['category'] for r in parsed}))}]\n"
        + "+++\n", encoding="utf-8")
    print(f"synced {len(parsed)} recipes; stats: {stats}")


if __name__ == "__main__":
    main()
