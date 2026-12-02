import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MACHINES = ROOT / "src/state_machines"
LIST = "scripts/state_machine_walks.json"
NOT_MACHINES = {"testing", "walk"}


def machines():
    return sorted(path.stem for path in MACHINES.glob("*.rs") if path.stem not in NOT_MACHINES)


def has_walk(machine):
    return (MACHINES / machine / "tests/walk.rs").exists()


def committed_pending():
    shown = subprocess.run(["git", "show", f"HEAD:{LIST}"], cwd=ROOT, capture_output=True, text=True)
    if shown.returncode != 0:
        return None
    return set(json.loads(shown.stdout)["pending"])


def problems():
    listed = json.loads((ROOT / LIST).read_text())
    exempt, pending = listed["exempt"], set(listed["pending"])
    known = set(machines())
    for machine in sorted(known):
        walked = has_walk(machine)
        if not walked and machine not in exempt and machine not in pending:
            yield (f"src/state_machines/{machine}.rs: add a random walk in src/state_machines/{machine}/tests/walk.rs "
                   f"(`state_machines::walk`; the Account one is the pattern), or exempt it in {LIST} with a reason if its events don't depend on history")
        if walked and (machine in exempt or machine in pending):
            yield f"{LIST}: {machine} has a walk now; remove it from the list"
    for machine in sorted((set(exempt) | pending) - known):
        yield f"{LIST}: {machine} isn't a state machine any more; remove it"
    before = committed_pending()
    if before is not None:
        for machine in sorted(pending - before):
            yield f"{LIST}: `pending` may only shrink; write a walk for {machine} instead of adding it"
