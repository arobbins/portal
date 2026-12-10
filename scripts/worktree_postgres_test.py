import os
import shutil
import socket
import subprocess
import tempfile
import time
import unittest
import uuid
from pathlib import Path

import worktree_postgres as postgres


def os_port(name):
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        return probe.getsockname()[1]


class Pure(unittest.TestCase):
    def test_the_url_is_the_dev_url_pointed_at_the_worktrees_server(self):
        self.assertEqual(postgres.server_url("postgres://app:p%40ss@db.local:5432/app_dev?sslmode=disable", 15500),
                         "postgres://app:p%40ss@localhost:15500/app_dev?sslmode=disable")
        self.assertEqual(postgres.server_url("postgres://db.local/app_dev", 15501),
                         "postgres://localhost:15501/app_dev")

    def test_the_role_mirrors_ci_a_non_superuser_that_can_create_databases(self):
        sql = postgres.owner_sql("postgres://ap%22p:it's@localhost/rust-websever")
        self.assertEqual(sql, "CREATE ROLE \"ap\"\"p\" LOGIN NOSUPERUSER NOCREATEROLE CREATEDB PASSWORD 'it''s';\n"
                              "CREATE DATABASE \"rust-websever\" OWNER \"ap\"\"p\";\n")

    def test_a_port_starts_from_the_worktrees_name_and_skips_busy_ones(self):
        first = postgres.choose_port("pricing", lambda port: True)
        self.assertEqual(postgres.choose_port("pricing", lambda port: True), first)
        self.assertIn(first, range(postgres.FIRST_PORT, postgres.FIRST_PORT + postgres.PORTS))
        following = postgres.choose_port("pricing", lambda port: port != first)
        self.assertEqual(following, postgres.FIRST_PORT + (first - postgres.FIRST_PORT + 1) % postgres.PORTS)

    def test_no_free_port_says_so(self):
        with self.assertRaisesRegex(RuntimeError, "no free port"):
            postgres.choose_port("pricing", lambda port: False)

    def test_the_newest_installed_major_is_used(self):
        root = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, root)
        self.assertIsNone(postgres.bin_dir(root))
        for major in ("9", "17", "19", "data"):
            (root / major / "bin").mkdir(parents=True)
            (root / major / "bin" / "initdb").touch()
        self.assertEqual(postgres.bin_dir(root), root / "19" / "bin")

    def test_the_postmaster_is_found_by_its_data_folder(self):
        data = Path("/w/.claude/worktrees/a/target/postgres")
        listing = ("  101 /Library/PostgreSQL/19/bin/postgres -D /w/.claude/worktrees/a/target/postgres\n"
                   "  102 /Library/PostgreSQL/19/bin/postgres -D /w/.claude/worktrees/ab/target/postgres\n"
                   "  103 postgres: checkpointer\n")
        self.assertEqual(postgres.postmasters(data, listing), [101])


@unittest.skipUnless(postgres.bin_dir(), "no Postgres install in /Library/PostgreSQL")
class RealServer(unittest.TestCase):
    def setUp(self):
        self.root = Path(tempfile.mkdtemp()) / f"wt-{uuid.uuid4().hex[:8]}"
        self.root.mkdir()
        self.addCleanup(shutil.rmtree, self.root.parent)
        self.addCleanup(self.stop)
        (self.root / ".env").write_text('DATABASE_URL="postgres://tester:secret@localhost/app_dev"\n')

    def stop(self):
        data = self.root / postgres.DATA
        postgres.stop_data(data)
        deadline = time.monotonic() + 60
        while postgres.postmasters(data) and time.monotonic() < deadline:
            time.sleep(0.1)

    def ensure(self):
        return postgres.ensure(self.root, choose=os_port)

    def psql(self, url, sql, user="tester", password="secret"):
        port = url.split("localhost:")[1].split("/")[0]
        return subprocess.run(
            [str(postgres.bin_dir() / "psql"), "-h", "localhost", "-p", port, "-U", user, "-d", "app_dev", "-w",
             "-Atc", sql], capture_output=True, text=True, env=dict(os.environ, PGPASSWORD=password))

    def test_a_worktree_gets_its_own_server_once_and_reuses_it(self):
        url = self.ensure()
        self.assertRegex(url, r"^postgres://tester:secret@localhost:\d+/app_dev$")
        role = self.psql(url, "SELECT rolsuper, rolcreatedb FROM pg_roles WHERE rolname = current_user")
        self.assertEqual(role.stdout, "f|t\n", role.stderr)
        self.assertEqual(self.psql(url, "CREATE DATABASE scratch").returncode, 0)
        self.assertEqual(self.ensure(), url)

    def test_only_the_role_with_its_password_can_connect(self):
        url = self.ensure()
        self.assertNotEqual(self.psql(url, "SELECT 1", user="postgres", password="").returncode, 0)
        self.assertNotEqual(self.psql(url, "SELECT 1", password="wrong").returncode, 0)

    def test_a_dev_url_without_a_password_is_refused(self):
        (self.root / ".env").write_text("DATABASE_URL=postgres://tester@localhost/app_dev\n")
        with self.assertRaisesRegex(RuntimeError, "no password"):
            self.ensure()

    def test_a_stopped_server_starts_again_on_the_same_port(self):
        url = self.ensure()
        self.stop()
        self.assertNotEqual(self.psql(url, "SELECT 1").returncode, 0)
        self.assertEqual(self.ensure(), url)
        self.assertEqual(self.psql(url, "SELECT 1").stdout, "1\n")


if __name__ == "__main__":
    unittest.main()
