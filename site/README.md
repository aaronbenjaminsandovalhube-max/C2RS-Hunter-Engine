# Project site

A [Zola](https://www.getzola.org/) (0.23.x) static site for C2RS Hunter Engine, published on GitHub
Pages. It lists the recipes committed in `recipes/` with their credits, hashes and commands.

## Layout

```
site/
├── config.toml                Zola config (base_url, repo and docs links, platforms)
├── content/
│   ├── _index.md              home page
│   └── recipes/
│       ├── _index.md          directory page      (generated, gitignored)
│       └── <slug>/
│           ├── index.md       page front matter   (generated, gitignored)
│           ├── recipe.toml    committed copy      (generated, gitignored)
│           ├── cover.webp     optional photo, 16:9 card cover      (tracked)
│           └── step-N.webp    optional photos for the install steps (tracked)
├── scripts/sync_recipes.py    generates the recipe pages
├── static/                    site.css, site.js
├── templates/                 base, index, recipes, recipe (Tera)
└── data/stats.json            optional release statistics (CI, gitignored)
```

## How it stays in sync

`sync_recipes.py` reads only the top-level `recipes/*.toml` files committed in `HEAD` (via
`git ls-tree` and `git show`). Untracked or locally modified recipes and `recipes/bases/` are
ignored, so local test recipes never reach the site. It writes the generated files above, including
the statistics in `content/recipes/_index.md`, and removes only the generated files of recipes that
are no longer committed. Photos are never written or deleted.

The generated files are not committed; CI runs the script before every build.

`data/stats.json` is optional: when present (`release_downloads_total`, `latest_version`,
`latest_url`) the home page shows the release total and links the latest release.

## Photos

Put `cover.webp` (about 640x360) and `step-1.webp` ... `step-5.webp` (about 800x440) in
`content/recipes/<slug>/`. The install guide always has five steps: 1 get the base game, 2 gather
the downloads, 3 import the recipe in the launcher, 4 Play, 5 optional build for Android, Wii U or
3DS. A step without a photo shows a built-in diagram. The command-line equivalents sit in a
collapsed section under the steps.

## Run it locally

```bash
python3 site/scripts/sync_recipes.py
zola --root site serve            # or: zola --root site build
```

## Submissions

The nav's Submit a Recipe button opens the `submit-recipe.yml` issue form.
