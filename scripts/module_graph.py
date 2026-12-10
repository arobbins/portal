#!/usr/bin/env python3
import json
import re
import sys
from collections import defaultdict, deque
from pathlib import Path

import clean_code
from file_text import read

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "src"
BASELINE = ROOT / "scripts" / "module_graph.json"

KERNEL = ("assets", "email", "ids", "routes", "secret", "site", "syntax", "time_zone", "utils")
INFRASTRUCTURE = (
    "action", "api", "components", "config", "entitlement", "env", "flash", "jobs", "layout", "listing",
    "mail", "mcp", "permission", "postmark", "rate_limit", "stripe", "theme", "user", "web",
)
COMPOSITION = ("app", "database_role", "health", "pages", "scratch_databases", "seed", "server", "sql_console", "state_machines")
LAYER_NAMES = ("kernel", "infrastructure", "feature", "composition")
FEATURE_PARTS = ("actions.rs", "actions", "queries.rs", "queries", "pages")

USE = re.compile(r"\buse\s+([^;]*);")
REEXPORT = re.compile(r"\bpub(?:\([\w:]+\))?\s+use\s+([^;]*);")
INLINE = re.compile(r"\b(crate|super)((?:::\w+)+)")
TEST_MOD = re.compile(r"#\[cfg\(test\)\]\s*(?:pub(?:\([\w:]+\))?\s+)?mod\s+(\w+)\s*;")


def module_path(path):
    parts = list(path.relative_to(SRC).with_suffix("").parts)
    return () if parts == ["main"] else tuple(parts)


def test_modules(files):
    tests = set()
    for path, module in files.items():
        for name in TEST_MOD.findall(read(path)):
            tests.add(module + (name,))
    return tests


def source_files():
    files = {path: module_path(path) for path in sorted(SRC.rglob("*.rs"))}
    tests = test_modules(files)

    def is_test(module, path):
        if clean_code.is_test_file(path) or path.stem.endswith("_tests") or "tests" in module[:-1]:
            return True
        return any(module[:depth] in tests for depth in range(1, len(module) + 1))

    return {path: module for path, module in files.items() if module and not is_test(module, path)}


def split_top(text):
    parts, depth, start = [], 0, 0
    for index, char in enumerate(text):
        depth += {"{": 1, "}": -1}.get(char, 0)
        if char == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    parts.append(text[start:])
    return [part for part in parts if part]


def expand(tree):
    if "{" not in tree:
        return [[segment for segment in tree.split("::") if segment]]
    head, _, rest = tree.partition("{")
    base = [segment for segment in head.split("::") if segment]
    paths = []
    for part in split_top(rest[: rest.rfind("}")]):
        for tail in expand(part):
            paths.append(base + ([] if tail == ["self"] else tail))
    return paths


def use_paths(statements):
    paths = []
    for statement in statements:
        tree = re.sub(r"\s+as\s+\w+", "", statement)
        paths.extend(expand(re.sub(r"\s+", "", tree)))
    return paths


def referenced_paths(code):
    paths = use_paths(USE.findall(code))
    for root, rest in INLINE.findall(USE.sub("", code)):
        paths.append([root] + rest.strip(":").split("::"))
    return paths


def absolute(module, segments, modules):
    segments = list(segments)
    if not segments:
        return None
    if segments[0] in ("super", "self", "crate"):
        base = list(module)
        while segments and segments[0] in ("super", "self", "crate"):
            head = segments.pop(0)
            base = [] if head == "crate" else base[:-1] if head == "super" else base
        return base + segments
    if module + (segments[0],) in modules:
        return list(module) + segments
    return None


DEFINES = r"\b(?:fn|struct|enum|const|static|type|trait|macro_rules!)\s+{}\b"


def defines(code, item):
    return re.search(DEFINES.format(re.escape(item)), code) is not None


def resolve(module, segments, modules, reexports):
    full = absolute(module, segments, modules)
    for _ in range(4):
        if full is None:
            return None
        prefix = next((length for length in range(len(full), 0, -1) if tuple(full[:length]) in modules), 0)
        if not prefix:
            return None
        owner, rest = tuple(full[:prefix]), full[prefix:]
        source = reexports.get((owner, rest[0])) if rest else None
        if source is None:
            return owner
        full = list(source) + rest[1:]
    return tuple(full[:prefix])


def reexport_map(files, modules):
    found, globs, codes = {}, defaultdict(list), {}
    for path, module in files.items():
        codes[module] = "\n".join(clean_code.production_lines(path))
    for module, code in codes.items():
        for segments in use_paths(REEXPORT.findall(code)):
            target = absolute(module, segments, modules)
            if not target or len(target) < 2:
                continue
            if segments[-1] == "*":
                globs[module].append(tuple(target[:-1]))
            else:
                found[(module, segments[-1])] = target[:-1]
    for module, sources in globs.items():
        for source in sources:
            for item in re.findall(DEFINES.format(r"(\w+)"), codes.get(source, "")):
                if not defines(codes[module], item):
                    found.setdefault((module, item), list(source))
    return found


def build_graph():
    files = source_files()
    modules = set(files.values())
    reexports = reexport_map(files, modules)
    graph = defaultdict(set)
    origin = {}
    for path, module in files.items():
        origin[module] = clean_code.relative(path)
        code = "\n".join(clean_code.production_lines(path))
        for segments in referenced_paths(code):
            target = resolve(module, segments, modules, reexports)
            if target and target != module and module[: len(target)] != target:
                graph[module].add(target)
    return modules, graph, origin


def features():
    return {
        folder.name
        for folder in SRC.iterdir()
        if folder.is_dir()
        and any((folder / part).exists() for part in FEATURE_PARTS)
        and folder.name not in KERNEL + INFRASTRUCTURE + COMPOSITION
    }


def layer_of(top, feature_names):
    for index, group in enumerate((KERNEL, INFRASTRUCTURE)):
        if top in group:
            return index
    if top in feature_names:
        return 2
    if top in COMPOSITION:
        return 3
    return None


def cycles(modules, graph):
    index, low, on_stack, stack, found, counter = {}, {}, set(), [], [], [0]
    for start in sorted(modules):
        if start in index:
            continue
        work = [(start, iter(sorted(graph[start])))]
        index[start] = low[start] = counter[0]
        counter[0] += 1
        stack.append(start)
        on_stack.add(start)
        while work:
            node, children = work[-1]
            child = next(children, None)
            if child is None:
                work.pop()
                if work:
                    low[work[-1][0]] = min(low[work[-1][0]], low[node])
                if low[node] == index[node]:
                    group = set()
                    while True:
                        member = stack.pop()
                        on_stack.discard(member)
                        group.add(member)
                        if member == node:
                            break
                    if len(group) > 1:
                        found.append(group)
            elif child not in index:
                index[child] = low[child] = counter[0]
                counter[0] += 1
                stack.append(child)
                on_stack.add(child)
                work.append((child, iter(sorted(graph[child]))))
            elif child in on_stack:
                low[node] = min(low[node], index[child])
    return found


def name(module):
    return "::".join(module)


def upward_imports(graph, origin):
    feature_names = features()
    edges, unclassified = set(), set()
    for source, targets in graph.items():
        source_layer = layer_of(source[0], feature_names)
        if source_layer is None:
            unclassified.add(source[0])
            continue
        for target in targets:
            target_layer = layer_of(target[0], feature_names)
            if target_layer is not None and target_layer > source_layer:
                edges.add(f"{origin[source]} -> {target[0]}")
    return edges, unclassified


def shortest_cycle(graph, group, start):
    previous, queue = {start: None}, deque([start])
    while queue:
        node = queue.popleft()
        for child in sorted(graph[node] & group):
            if child == start:
                path, step = [start], node
                while step is not None:
                    path.append(step)
                    step = previous[step]
                return " -> ".join(name(module) for module in reversed(path))
            if child not in previous:
                previous[child] = node
                queue.append(child)
    return name(start)


def current_state():
    modules, graph, origin = build_graph()
    groups = cycles(modules, graph)
    upward, unclassified = upward_imports(graph, origin)
    return modules, graph, groups, upward, unclassified


def snapshot(groups, upward):
    return {
        "cycles": sorted(sorted(name(module) for module in group) for group in groups),
        "upward_imports": sorted(upward),
    }


def load_baseline():
    return json.loads(BASELINE.read_text()) if BASELINE.exists() else {"cycles": [], "upward_imports": []}


def cycle_problems(graph, groups, allowed):
    for group in groups:
        names = {name(module) for module in group}
        home = next((set(cycle) for cycle in allowed if names <= set(cycle)), None)
        if home is None:
            joined = sorted(group, key=lambda module: (name(module) in set().union(*map(set, allowed or [[]])), name(module)))
            yield (
                f"module cycle of {len(group)} modules that the baseline doesn't allow: "
                f"{shortest_cycle(graph, group, joined[0])}; remove one of these imports (move the shared type to a module both can import)"
            )


def problems():
    _, graph, groups, upward, unclassified = current_state()
    baseline = load_baseline()
    found = [
        f"src/{top}: put the `{top}` module in a layer in scripts/module_graph.py (KERNEL, INFRASTRUCTURE or COMPOSITION; features are found automatically)"
        for top in sorted(unclassified)
    ]
    found.extend(cycle_problems(graph, groups, baseline["cycles"]))
    feature_names = features()
    for edge in sorted(upward - set(baseline["upward_imports"])):
        source, target = edge.split(" -> ")
        source_top = Path(source).relative_to("src").parts[0].removesuffix(".rs")
        found.append(
            f"{source}: imports `crate::{target}` ({LAYER_NAMES[layer_of(target, feature_names)]}) from the "
            f"{LAYER_NAMES[layer_of(source_top, feature_names)]} layer; invert it (a trait, a `Job`, or registration in `server`)"
        )
    current = snapshot(groups, upward)
    if current != baseline and not found:
        found.append("scripts/module_graph.json: the module graph got simpler; run `python3 scripts/module_graph.py --update` to lock it in")
    return found


def mean_reach(modules, graph):
    total = 0
    for start in modules:
        seen, queue = {start}, deque([start])
        while queue:
            for child in graph[queue.popleft()]:
                if child not in seen:
                    seen.add(child)
                    queue.append(child)
        total += len(seen) - 1
    return total / max(len(modules), 1)


def report():
    modules, graph, groups, upward, _ = current_state()
    sizes = sorted((len(group) for group in groups), reverse=True)
    print(f"modules: {len(modules)}, imports: {sum(len(targets) for targets in graph.values())}")
    print(f"cycles: {sizes} ({sum(sizes)} modules in cycles)")
    print(f"upward imports: {len(upward)}")
    print(f"mean transitive dependencies: {mean_reach(modules, graph):.0f}")


def update():
    _, _, groups, upward, _ = current_state()
    baseline = load_baseline()
    allowed = [set(cycle) for cycle in baseline["cycles"]]
    current = snapshot(groups, upward)
    grows = [cycle for cycle in current["cycles"] if not any(set(cycle) <= home for home in allowed)]
    new_edges = set(current["upward_imports"]) - set(baseline["upward_imports"])
    if BASELINE.exists() and (grows or new_edges):
        print("Refusing to update: the graph has new cycles or upward imports (see scripts/check_conventions.py)")
        sys.exit(1)
    BASELINE.write_text(json.dumps(current, indent=2) + "\n")
    print(f"Wrote {BASELINE.relative_to(ROOT)}")


if __name__ == "__main__":
    if "--update" in sys.argv:
        update()
    elif "--report" in sys.argv:
        report()
    else:
        found = problems()
        for problem in found:
            print(problem)
        sys.exit(1 if found else 0)
