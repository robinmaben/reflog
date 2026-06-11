"""Start reflog in demo mode — isolated from real data.

Usage:
    python start_demo.py          # seeds demo.db + starts API on :8000
    python start_demo.py --seed   # only re-seed the demo DB (no server)

Then open: http://localhost:5173/?demo
"""

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT))

from demo.seed_demo_db import create_demo_db


def main():
    parser = argparse.ArgumentParser(description="Start reflog in demo mode")
    parser.add_argument("--seed", action="store_true", help="Only seed the demo DB, don't start the server")
    parser.add_argument("--port", type=int, default=8000, help="API server port (default: 8000)")
    args = parser.parse_args()

    demo_db = ROOT / "demo.db"
    print("Seeding demo database...")
    create_demo_db(demo_db)

    if args.seed:
        print("Done. Start the API server manually and open http://localhost:5173/?demo")
        return

    print(f"\nStarting API server on port {args.port}...")
    print(f"Open http://localhost:5173/?demo in your browser\n")

    import uvicorn
    uvicorn.run("api.server:app", host="127.0.0.1", port=args.port, reload=True)


if __name__ == "__main__":
    main()
