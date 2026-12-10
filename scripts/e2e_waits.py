import re
from pathlib import Path

from file_text import read

ROOT = Path(__file__).resolve().parent.parent
FOLDERS = ("e2e/tests", "e2e/scenarios", "e2e/support")
ACTION = re.compile(r"\.(click|dblclick|tap|press|check|uncheck|setChecked|selectOption)\(")
WAITS = re.compile(r"\bexpect\b|waitFor|toHaveURL")
NAVIGATION = re.compile(r"\.(goto|reload|goBack|goForward)\(")
SLEEP = re.compile(r"\.waitForTimeout\(|\bawait\s+new\s+Promise\b[^;]*\bsetTimeout\(")
SLEEP_HELPER = "letTimePass"
CONTROL = re.compile(r"^(?:if|for|while|else|do|try|catch|finally|switch)\b")
FUNCTION = re.compile(r"(?:async\s+function\s+(\w+)|(\w+)\s*=\s*async\b)")
BLOCK_AFTER = (")", ">", "{", "}", ";", "")
BLOCK_KEYWORDS = ("else", "try", "finally", "do")
REGEX_AFTER = "(,=:[!&|?{};"


def _stripped_end(text, index):
    while index > 0 and text[index - 1].isspace():
        index -= 1
    return index


def _char_before(text, index):
    end = _stripped_end(text, index)
    return text[end - 1 : end]


def _block_starts(text, index):
    end = _stripped_end(text, index)
    return text[end - 1 : end] in BLOCK_AFTER or text.endswith(BLOCK_KEYWORDS, 0, end)


def _skip_string(text, index):
    quote = text[index]
    index += 1
    while index < len(text) and text[index] != quote:
        index += 2 if text[index] == "\\" else 1
    return index + 1


def _skip_regex(text, index):
    index += 1
    in_class = False
    while index < len(text) and (in_class or text[index] != "/"):
        if text[index] == "\\":
            index += 1
        elif text[index] in "[]":
            in_class = text[index] == "["
        index += 1
    return index + 1


def items(text):
    found, stack, start, index = [], [], 0, 0

    def finish(end):
        chunk = text[start:end]
        if chunk.strip():
            offset = start + len(chunk) - len(chunk.lstrip())
            found.append(("stmt", text.count("\n", 0, offset) + 1, " ".join(chunk.split())))

    while index < len(text):
        char = text[index]
        if char in "'\"`":
            index = _skip_string(text, index)
            continue
        if text.startswith("//", index):
            newline = text.find("\n", index)
            index = newline if newline != -1 else len(text)
            continue
        if char == "/" and _char_before(text, index) in REGEX_AFTER:
            index = _skip_regex(text, index)
            continue
        if char == "{" and _block_starts(text, index):
            finish(index)
            found.append(("open", None, None))
            stack.append("block")
            start = index + 1
        elif char == "}" and stack and stack[-1] == "block":
            finish(index)
            found.append(("close", None, None))
            stack.pop()
            start = index + 1
        elif char in "({[":
            stack.append(char)
        elif char in ")}]" and stack:
            stack.pop()
        elif char == ";" and (not stack or stack[-1] == "block"):
            finish(index)
            start = index + 1
        index += 1
    finish(len(text))
    return found


def _function_name(text):
    if not text or "async" not in text:
        return None
    match = FUNCTION.search(text)
    return match and (match.group(1) or match.group(2))


def navigating_helpers(parsed_files):
    names = set()
    for parsed in parsed_files.values():
        for position, (kind, _, _) in enumerate(parsed[1:-1], start=1):
            header, first = parsed[position - 1], parsed[position + 1]
            name = header[0] == "stmt" and _function_name(header[2])
            if kind == "open" and name and first[0] == "stmt" and NAVIGATION.search(first[2]):
                names.add(name)
    return names


def scan(files):
    parsed_files = {path: items(text) for path, text in files.items()}
    helpers = navigating_helpers(parsed_files)
    calls = re.compile(r"\b(" + "|".join(sorted(helpers)) + r")\(") if helpers else None
    problems = []
    for path, parsed in sorted(parsed_files.items()):
        functions, previous, header = [], None, None
        for kind, line, statement in parsed:
            if kind == "open":
                functions.append(_function_name(header))
                if not (header and CONTROL.match(header)):
                    previous = None
                header = None
                continue
            if kind == "close":
                functions and functions.pop()
                continue
            header = statement
            if _function_name(statement):
                previous = None
                continue
            if CONTROL.match(statement):
                continue
            navigates = NAVIGATION.search(statement) or (calls and calls.search(statement))
            if previous and navigates and ACTION.search(previous) and not WAITS.search(previous):
                problems.append(
                    f"{path}:{line}: navigates right after an action without checking its result; "
                    "assert the result first (toHaveURL, a heading or text), or this navigation can cut the action off"
                )
            if SLEEP.search(statement) and SLEEP_HELPER not in functions:
                problems.append(
                    f"{path}:{line}: fixed sleep; wait for the outcome instead (expect.poll, toHaveURL, waitForResponse), "
                    f"or call {SLEEP_HELPER}(ms) to show nothing changes for a while"
                )
            previous = statement
    return problems


def problems():
    files = {}
    for folder in FOLDERS:
        for path in sorted((ROOT / folder).rglob("*.ts")):
            files[path.relative_to(ROOT).as_posix()] = read(path)
    return scan(files)
