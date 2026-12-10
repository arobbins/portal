#!/usr/bin/env python3
import os
import re
import sys
from pathlib import Path

import worktree_postgres

TEST_BINARY = re.compile(r"-[0-9a-f]{16}$")

binary, *args = sys.argv[1:]
if TEST_BINARY.search(os.path.basename(binary)):
    try:
        url = worktree_postgres.url_for(Path(__file__).resolve().parent)
    except RuntimeError as error:
        print(f"This worktree's own Postgres server didn't start, so its Rust tests can't run: {error}",
              file=sys.stderr, flush=True)
        sys.exit(1)
    if url:
        os.environ["DATABASE_URL"] = url
os.execv(binary, [binary, *args])
