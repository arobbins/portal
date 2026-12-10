import re
from pathlib import Path

from file_text import read

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
STYLEGUIDE = "src/pages/styleguide/"
BROWSER_ENTRY = re.compile(r"#\[(procedure|shard)\]\s*(?:pub(?:\([a-z]+\))? )?async fn (\w+)")
SIGNED_IN_CHECK = re.compile(r"\b(browser_caller|admin_caller|require_browser_caller)\(cx\)")
FUNCTION = re.compile(r"^(?:pub(?:\([a-z]+\))? )?(?:async )?fn (\w+)", re.M)
PROBLEM_IMPL = re.compile(r"impl ActionProblem for (\w+)")
ENUM = re.compile(r"pub(?:\([a-z]+\))? enum (\w+) \{(.*?)\n\}", re.S)
UNIT_VARIANT = re.compile(r"^    (\w+),", re.M)
NAMED_VARIANT = re.compile(r"(?=\b(\w+)::(\w+)\b)")
TEST_SPLIT = "#[cfg(test)]"


def is_test_file(relative):
    name = relative.rsplit("/", 1)[-1]
    return (
        name in ("tests.rs", "testing.rs")
        or name.endswith("_tests.rs")
        or "/tests/" in relative
        or relative.startswith("src/state_machines")
    )


def sources():
    code, tests = {}, []
    for path in sorted(SRC.rglob("*.rs")):
        relative = path.relative_to(ROOT).as_posix()
        text = read(path)
        if is_test_file(relative):
            tests.append(text)
            continue
        production, _, inline_tests = text.partition(TEST_SPLIT)
        code[relative] = production
        tests.append(inline_tests)
    return code, "\n".join(tests)


def bodies(text):
    starts = [(match.start(), match.group(1)) for match in FUNCTION.finditer(text)]
    ends = [start for start, _ in starts[1:]] + [len(text)]
    return {name: text[start:end] for (start, name), end in zip(starts, ends)}


def checks_sign_in(name, functions, seen=()):
    body = functions.get(name, "")
    if SIGNED_IN_CHECK.search(body):
        return True
    called = [other for other in functions if other not in (*seen, name) and re.search(rf"\b{other}\(", body)]
    return any(checks_sign_in(other, functions, (*seen, name)) for other in called)


def unguarded_entries(code):
    found = []
    for relative, text in code.items():
        if relative.startswith(STYLEGUIDE):
            continue
        functions = bodies(text)
        for kind, name in BROWSER_ENTRY.findall(text):
            if not checks_sign_in(name, functions):
                found.append(
                    f"{relative}: #[{kind}] `{name}` never calls browser_caller(cx) or admin_caller(cx); "
                    "its arguments are user input and skip page guards, so check the caller first"
                )
    return found


def untested_problems(code, tests):
    problem_enums = {name for text in code.values() for name in PROBLEM_IMPL.findall(text)}
    named = set(NAMED_VARIANT.findall(tests))
    found = []
    for relative, text in code.items():
        for name, body in ENUM.findall(text):
            if name not in problem_enums:
                continue
            for variant in UNIT_VARIANT.findall(body):
                if (name, variant) not in named:
                    found.append(
                        f"{relative}: no Rust test names {name}::{variant}; "
                        "add a test that makes the action return it"
                    )
    return found


def problems():
    code, tests = sources()
    return unguarded_entries(code) + untested_problems(code, tests)


if __name__ == "__main__":
    print("\n".join(problems()) or "Safety checks OK")
