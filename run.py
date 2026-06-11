"""
reflog — single entry point.
Checks auth, runs collectors, starts the API server.

Usage:
    python run.py              # collect + serve
    python run.py --serve-only # skip collection, just start API
    python run.py --collect    # collect only, don't start server
"""

import os
import subprocess
import sys
from pathlib import Path

IS_WINDOWS = sys.platform == 'win32'
AZ_CMD = 'az.cmd' if IS_WINDOWS else 'az'

ROOT = Path(__file__).resolve().parent


def check_az_login():
    """Check if Azure CLI is authenticated. If not, trigger login."""
    print("Checking Azure CLI auth...")
    result = subprocess.run(
        [AZ_CMD, "account", "get-access-token", "--resource", "499b84ac-1321-427f-aa17-267ca6975798", "--query", "accessToken", "-o", "tsv"],
        capture_output=True, text=True, timeout=10,
    )
    if result.returncode != 0 or not result.stdout.strip():
        print("Not authenticated. Opening Azure login...")
        subprocess.run([AZ_CMD, "login"], timeout=120)
        # Verify
        result = subprocess.run(
            [AZ_CMD, "account", "get-access-token", "--resource", "499b84ac-1321-427f-aa17-267ca6975798", "--query", "accessToken", "-o", "tsv"],
            capture_output=True, text=True, timeout=10,
        )
        if result.returncode != 0:
            print("ERROR: Azure login failed. Cannot proceed.")
            sys.exit(1)
    print("Azure CLI: authenticated OK")


def check_config():
    """Check if config.yaml exists."""
    config_path = ROOT / "config.yaml"
    if not config_path.exists():
        print(f"No config.yaml found at {config_path}")
        print("Start the app and go to Settings to configure, or copy config.template.yaml to config.yaml")
        return False
    return True


def init_db():
    """Initialize database if it doesn't exist."""
    db_path = ROOT / "control-center.db"
    if not db_path.exists():
        print("Initializing database...")
        subprocess.run([sys.executable, str(ROOT / "init_db.py")], cwd=str(ROOT), timeout=10)


def run_collectors():
    """Run all data collectors."""
    print("\n=== Running collectors ===")
    result = subprocess.run(
        ["powershell", "-ExecutionPolicy", "Bypass", "-File", str(ROOT / "collect_all.ps1"), "-DefaultOnly"],
        capture_output=False, cwd=str(ROOT), timeout=180,
    )
    if result.returncode != 0:
        print("WARNING: Some collectors may have failed")


def start_server(port=8000):
    """Start the FastAPI server."""
    print(f"\n=== Starting API server on port {port} ===")
    print(f"Open http://localhost:5173 in your browser")
    print(f"Press Ctrl+C to stop\n")
    subprocess.run(
        [sys.executable, "-m", "uvicorn", "api.server:app", "--port", str(port), "--host", "0.0.0.0", "--reload"],
        cwd=str(ROOT),
    )


def main():
    args = sys.argv[1:]
    serve_only = "--serve-only" in args
    collect_only = "--collect" in args

    if not serve_only:
        # Check prerequisites
        if check_config():
            check_az_login()
            init_db()
            run_collectors()
        else:
            print("Skipping collection (no config). Starting server for setup...")

    if not collect_only:
        start_server()


if __name__ == "__main__":
    main()
