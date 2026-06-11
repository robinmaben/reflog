"""Initialize the control-center SQLite database from schema.sql."""

import sqlite3
import sys
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parent


def load_config():
    with open(ROOT / "config.yaml", encoding="utf-8") as f:
        return yaml.safe_load(f)


def init_db(db_path: Path):
    schema = (ROOT / "schema.sql").read_text(encoding="utf-8")
    conn = sqlite3.connect(str(db_path))
    conn.executescript(schema)
    conn.close()
    print(f"Database initialized at {db_path}")


def seed_repos(db_path: Path, config: dict):
    """Insert repo rows from config.yaml if they don't exist."""
    import json

    conn = sqlite3.connect(str(db_path))
    cur = conn.cursor()
    for name, repo in config["repos"].items():
        paths_json = json.dumps(repo["paths"])
        cur.execute(
            """INSERT OR IGNORE INTO repos (name, paths, ado_repo_id, default_branch)
               VALUES (?, ?, ?, ?)""",
            (name, paths_json, repo["guid"], repo["default_branch"]),
        )
    conn.commit()
    conn.close()
    print(f"Seeded {len(config['repos'])} repos")


def main():
    config = load_config()
    db_path = ROOT / config["db"]["path"]
    init_db(db_path)
    seed_repos(db_path, config)


if __name__ == "__main__":
    main()
