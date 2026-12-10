#!/usr/bin/env python3
import fcntl
import hashlib
import os
import secrets
import shutil
import signal
import socket
import subprocess
import sys
from pathlib import Path
from urllib.parse import unquote, urlsplit, urlunsplit

FIRST_PORT = 15433
PORTS = 800
INSTALLS = Path("/Library/PostgreSQL")
DATA = "target/postgres"
READY = "worktree.ready"
CONF = "worktree.conf"
SETTINGS = (
    "listen_addresses = 'localhost'",
    "unix_socket_directories = ''",
    "fsync = off",
    "synchronous_commit = off",
    "full_page_writes = off",
    "max_connections = 100",
)


def checkout(start):
    lines = subprocess.run(
        ["git", "-C", str(start), "rev-parse", "--show-toplevel", "--absolute-git-dir", "--path-format=absolute",
         "--git-common-dir"],
        capture_output=True, text=True,
    ).stdout.split("\n")
    if len(lines) < 3 or not lines[0]:
        return None, False
    return Path(lines[0]), lines[1] != lines[2]


def slug(root):
    text = "".join(c if c.isalnum() else "_" for c in root.name.lower())
    return "_".join(part for part in text.split("_") if part)


def bin_dir(installs=INSTALLS):
    found = [path.parent for path in installs.glob("*/bin/initdb") if path.parent.parent.name.isdigit()]
    return max(found, key=lambda path: int(path.parent.name)) if found else None


def dev_url(root):
    env = root / ".env"
    if not env.exists():
        return None
    for line in env.read_text().splitlines():
        if line.startswith("DATABASE_URL="):
            return line.removeprefix("DATABASE_URL=").strip().strip('"')
    return None


def server_url(url, port):
    parts = urlsplit(url)
    userinfo = parts.netloc.rpartition("@")[0]
    host = f"{userinfo}@localhost:{port}" if userinfo else f"localhost:{port}"
    return urlunsplit((parts.scheme, host, parts.path, parts.query, ""))


def free(port):
    for family, host in ((socket.AF_INET, "127.0.0.1"), (socket.AF_INET6, "::1")):
        with socket.socket(family) as probe:
            try:
                probe.bind((host, port))
            except OSError:
                return False
    return True


def choose_port(name, is_free=free):
    start = int(hashlib.sha256(name.encode()).hexdigest()[:8], 16) % PORTS
    for step in range(PORTS):
        port = FIRST_PORT + (start + step) % PORTS
        if is_free(port):
            return port
    raise RuntimeError(f"no free port in {FIRST_PORT}-{FIRST_PORT + PORTS - 1}")


def configured_port(data):
    conf = data / CONF
    if not conf.exists():
        return None
    for line in conf.read_text().splitlines():
        if line.startswith("port = "):
            return int(line.removeprefix("port = "))
    return None


def configure(data, port):
    (data / CONF).write_text("\n".join((*SETTINGS, f"port = {port}")) + "\n")


def sql_identifier(text):
    return '"' + text.replace('"', '""') + '"'


def sql_literal(text):
    return "'" + text.replace("'", "''") + "'"


def owner_sql(url):
    parts = urlsplit(url)
    role = unquote(parts.username or "postgres")
    password = unquote(parts.password or "")
    if not password:
        raise RuntimeError("the dev DATABASE_URL has no password, and the worktree's server only lets a role in "
                           "with one")
    database = unquote(parts.path.lstrip("/")) or role
    return (f"CREATE ROLE {sql_identifier(role)} LOGIN NOSUPERUSER NOCREATEROLE CREATEDB "
            f"PASSWORD {sql_literal(password)};\n"
            f"CREATE DATABASE {sql_identifier(database)} OWNER {sql_identifier(role)};\n")


def running(bins, data):
    return subprocess.run([str(bins / "pg_ctl"), "-D", str(data), "status"], capture_output=True).returncode == 0


def start(bins, data, log):
    result = subprocess.run([str(bins / "pg_ctl"), "-D", str(data), "-l", str(log), "-w", "-t", "60", "start"],
                            capture_output=True, text=True)
    if result.returncode != 0:
        raise RuntimeError(f"pg_ctl start failed (log: {log}): {result.stderr.strip() or result.stdout.strip()}")


def create(bins, data, log, name, url, choose):
    sql = owner_sql(url)
    if data.exists():
        stop_data(data)
        shutil.rmtree(data)
    data.parent.mkdir(parents=True, exist_ok=True)
    superuser = secrets.token_urlsafe(24)
    password_file = data.parent / "postgres.password"
    password_file.write_text(superuser)
    password_file.chmod(0o600)
    try:
        result = subprocess.run(
            [str(bins / "initdb"), "-D", str(data), "-U", "postgres", "--auth=scram-sha-256",
             f"--pwfile={password_file}", "-E", "UTF8", "--locale=C", "--no-instructions"],
            capture_output=True, text=True,
        )
    finally:
        password_file.unlink(missing_ok=True)
    if result.returncode != 0:
        raise RuntimeError(f"initdb failed: {result.stderr.strip()}")
    with open(data / "postgresql.conf", "a") as conf:
        conf.write(f"\ninclude_if_exists = '{CONF}'\n")
    port = choose(name)
    configure(data, port)
    start(bins, data, log)
    result = subprocess.run(
        [str(bins / "psql"), "-h", "localhost", "-p", str(port), "-U", "postgres", "-d", "postgres", "-q", "-w",
         "-v", "ON_ERROR_STOP=1"],
        input=sql, capture_output=True, text=True, env={**os.environ, "PGPASSWORD": superuser},
    )
    if result.returncode != 0:
        raise RuntimeError(f"creating the role and database failed: {result.stderr.strip()}")
    (data / READY).touch()
    return port


def ensure(root, bins=None, choose=choose_port):
    bins = bins or bin_dir()
    url = dev_url(root)
    if bins is None or url is None:
        return None
    data = root / DATA
    log = root / "target" / "postgres.log"
    data.parent.mkdir(parents=True, exist_ok=True)
    with open(root / "target" / "postgres.lock", "w") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if not (data / READY).exists():
            port = create(bins, data, log, slug(root), url, choose)
        elif running(bins, data):
            port = configured_port(data)
        else:
            port = configured_port(data)
            if port is None or not free(port):
                port = choose(slug(root))
                configure(data, port)
            start(bins, data, log)
    return server_url(url, port)


def postmasters(data, ps_output=None):
    if ps_output is None:
        ps_output = subprocess.run(["ps", "-Ao", "pid=,command="], capture_output=True, text=True).stdout
    found = []
    for line in ps_output.splitlines():
        pid, _, command = line.strip().partition(" ")
        if command.endswith(f"postgres -D {data}") or command.endswith(f'postgres -D "{data}"'):
            found.append(int(pid))
    return found


def stop_data(data):
    for pid in postmasters(data):
        try:
            os.kill(pid, signal.SIGINT)
        except ProcessLookupError:
            pass


def url_for(start_dir):
    root, worktree = checkout(start_dir)
    if root is None or not worktree:
        return None
    return ensure(root)


def main(argv):
    if argv[:1] == ["url"]:
        url = url_for(Path.cwd())
        if url:
            print(url)
        return 0
    if len(argv) == 2 and argv[0] == "stop":
        stop_data(Path(argv[1]).resolve() / DATA)
        return 0
    print("usage: scripts/worktree_postgres.py url | stop <worktree path>", file=sys.stderr)
    return 2


if __name__ == "__main__":
    try:
        sys.exit(main(sys.argv[1:]))
    except RuntimeError as error:
        print(f"worktree Postgres: {error}", file=sys.stderr)
        sys.exit(1)
