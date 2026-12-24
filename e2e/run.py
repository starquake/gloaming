#!/usr/bin/env python3
"""Run Gloaming's end-to-end tests, each in a private session of its own.

    python3 e2e/run.py              every test
    python3 e2e/run.py ticking      the tests whose name contains "ticking"
    python3 e2e/run.py --list       their names

Inside the dev container only (`tools/e2e` gets there from the host). For
every test: a fresh scratch folder in /tmp with its own runtime,
configuration, data and cache folders, an environment with nothing of the
host's display or session bus in it, and `dbus-run-session` around a child
process that starts the session (`harness.Session`), runs the test and
tears it all down. A failing test leaves a screenshot, the logs, the
settings and the accessibility tree in `out/e2e/<test>/`.

Exit code 0 when every test passed (expected failures count as passed),
1 otherwise.
"""

import argparse
import importlib
import inspect
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
OUT = os.path.join(ROOT, "out", "e2e")
TEST_MODULES = ["test_gallery", "test_search", "test_editing", "test_updates", "test_dimming", "test_effects", "test_parity"]
TIMEOUT = 180


def tests():
    """(name, function) of every test, in file order."""
    sys.path.insert(0, HERE)
    found = []
    for module_name in TEST_MODULES:
        module = importlib.import_module(module_name)
        for name, fn in inspect.getmembers(module, inspect.isfunction):
            if name.startswith("test_") and fn.__module__ == module_name:
                found.append((name, fn))
    found.sort(key=lambda t: inspect.getsourcelines(t[1])[1])
    return found


def scrubbed_env(scratch):
    """Only what the session needs; nothing that leads to the host's
    display or bus."""
    env = {
        k: os.environ[k]
        for k in ("PATH", "HOME", "USER", "LANG", "TERM", "SHELL")
        if k in os.environ
    }
    run = os.path.join(scratch, "run")
    os.makedirs(run, mode=0o700)
    env.update(
        XDG_RUNTIME_DIR=run,
        XDG_CONFIG_HOME=os.path.join(scratch, "config"),
        XDG_DATA_HOME=os.path.join(scratch, "data"),
        XDG_CACHE_HOME=os.path.join(scratch, "cache"),
        GSETTINGS_BACKEND="memory",
        LANG="C.UTF-8",
        TZ="UTC",
        PYTHONDONTWRITEBYTECODE="1",
    )
    return env


def run_one(name, app, keep):
    scratch = tempfile.mkdtemp(prefix=f"gloaming-e2e-{name}-")
    env = scrubbed_env(scratch)
    evidence = os.path.join(OUT, name)
    shutil.rmtree(evidence, ignore_errors=True)
    cmd = [
        "dbus-run-session",
        "--",
        sys.executable,
        "-u",
        os.path.abspath(__file__),
        "--child",
        name,
        "--scratch",
        scratch,
        "--app",
        app,
        "--evidence",
        evidence,
    ]
    started = time.monotonic()
    log_path = os.path.join(scratch, "test.log")
    with open(log_path, "w") as log:
        # A process group of its own: everything the test starts (the bus,
        # Mutter, PipeWire, the app) goes with it at the end, and nothing else.
        proc = subprocess.Popen(
            cmd, env=env, stdout=log, stderr=subprocess.STDOUT, start_new_session=True
        )
        try:
            code = proc.wait(TIMEOUT)
        except subprocess.TimeoutExpired:
            code = "timeout"
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        proc.wait()
    seconds = time.monotonic() - started
    with open(log_path) as f:
        output = f.read()
    if code == "timeout":
        output += f"\nkilled after {TIMEOUT} s\n"
    status = {0: "pass", 3: "xfail", 4: "XPASS"}.get(code, "FAIL")
    if status in ("FAIL", "XPASS"):
        os.makedirs(evidence, exist_ok=True)
        shutil.copy(log_path, evidence)
    if not keep:
        shutil.rmtree(scratch, ignore_errors=True)
    return status, seconds, output


def child(args):
    """Inside dbus-run-session: one test in one session."""
    sys.path.insert(0, HERE)
    import harness

    fn = dict(tests())[args.child]
    session = harness.Session(args.scratch, args.app)
    expected = getattr(fn, "expected_failure", None)
    code = 0
    try:
        session.start()
        fn(session)
        if expected:
            print(f"XPASS: expected to fail ({expected}) but passed")
            code = 4
    except Exception:  # noqa: BLE001 - every failure is reported
        traceback.print_exc()
        if expected:
            print(f"expected failure: {expected}")
            code = 3
        else:
            code = 1
    if code in (1, 4):
        for note in session.save_evidence(args.evidence):
            print("evidence:", note)
    session.stop()
    sys.exit(code)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("names", nargs="*", help="run the tests whose names contain these")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--keep", action="store_true", help="keep the scratch folders")
    parser.add_argument("-v", "--verbose", action="store_true", help="show every test's output")
    parser.add_argument(
        "--app", default=os.path.join(ROOT, "target", "debug", "gloaming-app")
    )
    parser.add_argument("--child", help=argparse.SUPPRESS)
    parser.add_argument("--scratch", help=argparse.SUPPRESS)
    parser.add_argument("--evidence", help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.child:
        child(args)
        return
    selected = [
        name for name, _ in tests() if not args.names or any(n in name for n in args.names)
    ]
    if args.list:
        print("\n".join(selected))
        return
    if not selected:
        print("no such test")
        sys.exit(1)
    if not os.path.exists(args.app):
        print(f"no app at {args.app}; build it with `cargo build -p gloaming-app`")
        sys.exit(1)
    results = []
    began = time.monotonic()
    for name in selected:
        print(f"{name} ...", end=" ", flush=True)
        status, seconds, output = run_one(name, args.app, args.keep)
        print(f"{status} ({seconds:.1f} s)")
        if status != "pass" and (args.verbose or status in ("FAIL", "XPASS")):
            print("    " + output.rstrip().replace("\n", "\n    "))
            if status != "xfail":
                print(f"    evidence: {os.path.relpath(os.path.join(OUT, name), ROOT)}/")
        elif args.verbose:
            print("    " + output.rstrip().replace("\n", "\n    "))
        results.append((name, status, seconds))
    total = time.monotonic() - began
    width = max(len(n) for n, _, _ in results)
    print()
    for name, status, seconds in results:
        print(f"  {name:<{width}}  {status:<5}  {seconds:5.1f} s")
    failed = [n for n, s, _ in results if s in ("FAIL", "XPASS")]
    passed = len(results) - len(failed)
    print(f"\n{passed} of {len(results)} passed, {len(failed)} failed, in {total:.0f} s")
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
