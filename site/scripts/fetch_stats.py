#!/usr/bin/env python3
"""fetch_stats.py: write site/data/stats.json from the GitHub releases API.

{"release_downloads_total": int, "latest_version": str, "latest_url": str,
 "generated": "YYYY-MM-DD"}

Sums every asset's download_count over all non-draft releases. Uses GITHUB_TOKEN
when set, otherwise the unauthenticated API. On any failure it writes nothing
and exits 0, so the site builds without the figures. Standard library only.
"""
import datetime
import json
import os
import sys
import urllib.request
from pathlib import Path

REPO = "isaiahboland-dotcom/C2RS-Hunter-Engine"
OUT = Path(__file__).resolve().parents[1] / "data" / "stats.json"


def get(url):
    req = urllib.request.Request(url, headers={
        "Accept": "application/vnd.github+json",
        "User-Agent": "c2rs-site-stats",
        "X-GitHub-Api-Version": "2022-11-28",
    })
    token = os.environ.get("GITHUB_TOKEN")
    if token:
        req.add_header("Authorization", f"Bearer {token}")
    with urllib.request.urlopen(req, timeout=30) as resp:
        return json.load(resp)


def main():
    try:
        releases, page = [], 1
        while page <= 20:
            chunk = get(f"https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}")
            if not chunk:
                break
            releases += chunk
            page += 1
        releases = [r for r in releases if not r.get("draft")]
        if not releases:
            raise ValueError("no published releases")
        total = sum(a.get("download_count", 0) for r in releases for a in r.get("assets", []))
        stable = [r for r in releases if not r.get("prerelease")] or releases
        latest = max(stable, key=lambda r: r.get("published_at") or r.get("created_at") or "")
        stats = {
            "release_downloads_total": int(total),
            "latest_version": latest["tag_name"],
            "latest_url": latest["html_url"],
            "generated": datetime.date.today().isoformat(),
        }
    except Exception as e:  # network, rate limit, bad JSON: the site falls back
        print(f"fetch_stats: skipped ({type(e).__name__}: {e})", file=sys.stderr)
        return 0
    OUT.parent.mkdir(parents=True, exist_ok=True)
    OUT.write_text(json.dumps(stats, indent=2) + "\n", encoding="utf-8")
    print(f"fetch_stats: {stats['release_downloads_total']} downloads, latest {stats['latest_version']}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
