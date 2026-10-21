"""Launch a Windows job hidden and durably record its owned child's actual exit.

Usage: python tools/supervise-training.py launch --job JOB.json --out NEW_DIRECTORY

JOB.json contains command (argv with an absolute executable first), cwd,
expected_image and expected_image_sha256. The background supervisor creates the
child itself; this tool never attaches to an existing PID. final-process.json is
the child completion evidence. supervisor-launch.json only records helper launch.
"""
import argparse
import ctypes
from ctypes import wintypes
import datetime
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import time
import traceback


def now():
    return datetime.datetime.now(datetime.timezone.utc).isoformat()


def persist(path, value):
    """Replace a receipt atomically, retrying transient Windows sharing errors."""
    raw = (json.dumps(value, indent=2, allow_nan=False) + "\n").encode("utf-8")
    temporary = path.with_suffix(".tmp")
    for attempt in range(20):
        try:
            temporary.write_bytes(raw)
            temporary.replace(path)
            return
        except PermissionError:
            if attempt == 19:
                raise
            time.sleep(0.05)


def query_image(process):
    """Query the Popen-owned Windows handle, never a reopened/reused PID."""
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    query = kernel.QueryFullProcessImageNameW
    query.argtypes = [ctypes.c_void_p, wintypes.DWORD, wintypes.LPWSTR,
                     ctypes.POINTER(wintypes.DWORD)]
    query.restype = wintypes.BOOL
    size = wintypes.DWORD(32768)
    buffer = ctypes.create_unicode_buffer(size.value)
    if not query(int(process._handle), 0, buffer, ctypes.byref(size)):
        raise ctypes.WinError(ctypes.get_last_error())
    return str(Path(buffer.value).resolve())


def run_job(job, folder, post_exit_query=query_image):
    """Own one child; commit wait()'s result before optional exit diagnostics."""
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    final = folder / "final-process.json"
    # A direct worker invocation may bypass launch_job's exclusive directory.
    # Preserve any prior child evidence before entering the error-receipt path.
    for marker in ("prelaunch.json", "start-process.json", "final-process.json",
                   "child.stdout.log", "child.stderr.log"):
        prior = folder / marker
        if prior.exists():
            raise FileExistsError(prior)
    process = None
    observed_exit = None
    start = None
    errors = []
    try:
        if sys.platform != "win32":
            raise OSError("Windows process handles and CREATE_NO_WINDOW are required")
        command = job["command"]
        if not isinstance(command, list) or not command or not all(isinstance(v, str) for v in command):
            raise ValueError("command must be a nonempty argv list of strings")
        expected = Path(job["expected_image"]).resolve(strict=True)
        if not Path(command[0]).is_absolute() or Path(command[0]).resolve(strict=True) != expected:
            raise ValueError("command executable differs from expected absolute image")
        image_sha = hashlib.sha256(expected.read_bytes()).hexdigest()
        if image_sha != job["expected_image_sha256"]:
            raise ValueError("prelaunch executable SHA mismatch")
        persist(folder / "prelaunch.json", {
            "checked_utc": now(), "command": command, "expected_image": str(expected),
            "executable_sha256": image_sha,
            "ownership": "this supervisor creates and waits its own Popen child",
        })
        with (folder / "child.stdout.log").open("xb") as stdout, \
                (folder / "child.stderr.log").open("xb") as stderr:
            process = subprocess.Popen(
                command, cwd=job["cwd"], stdin=subprocess.DEVNULL, stdout=stdout,
                stderr=stderr, close_fds=True, creationflags=subprocess.CREATE_NO_WINDOW,
            )
            # Inspect before waiting. A child that wins the early-exit race
            # leaves an explicit identity limitation, not a discarded exit.
            try:
                alive = process.poll() is None
                image = query_image(process) if alive else None
                start = {
                    "checked_utc": now(), "pid": process.pid, "alive_when_checked": alive,
                    "expected_image": str(expected), "actual_image": image,
                    "image_matches": image == str(expected) if image is not None else None,
                    "executable_sha256": image_sha,
                }
            except Exception as error:
                start = {
                    "checked_utc": now(), "pid": process.pid, "expected_image": str(expected),
                    "executable_sha256": image_sha, "image_matches": None,
                    "identity_error": repr(error),
                }
            try:
                persist(folder / "start-process.json", start)
            except Exception as error:
                errors.append({"start_receipt_error": repr(error)})
            observed_exit = process.wait()
            # No post-exit image/path/hash lookup precedes the exit commit.
            receipt = {
                "finished_utc": now(), "pid": process.pid, "actual_exit_code": observed_exit,
                "exit_observation": "owned Popen.wait() return value", "start_identity": start,
                "errors_before_exit_commit": errors, "status": "exited",
            }
            persist(final, receipt)
    except Exception as error:
        if not final.exists():
            failure = {
                "finished_utc": now(), "pid": process.pid if process else None,
                "actual_exit_code": observed_exit,
                "status": ("observed exit; primary receipt commit failed" if observed_exit is not None
                           else "supervision failed; actual exit unknown"),
                "error": repr(error), "traceback": traceback.format_exc(), "start_identity": start,
            }
            try:
                persist(final, failure)
            except Exception:
                # Persistent filesystem failure cannot be represented as a
                # successful receipt. Preserve the facts in supervisor stderr.
                print(json.dumps(failure), file=sys.stderr, flush=True)
        raise
    try:
        post = {"checked_utc": now(), "actual_image": post_exit_query(process),
                "status": "post-exit image lookup succeeded"}
    except Exception as error:
        post = {"checked_utc": now(), "status": "post-exit image lookup unavailable",
                "error": repr(error)}
    # Diagnostics never modify the already committed final-process.json.
    try:
        persist(folder / "post-exit-diagnostics.json", post)
    except Exception as error:
        print("optional diagnostics write failed:", repr(error), file=sys.stderr, flush=True)
    return receipt


def launch_job(job, folder):
    """Start the owning helper hidden; the output directory must be new."""
    folder = Path(folder).resolve()
    folder.mkdir(parents=True, exist_ok=False)
    persist(folder / "job.json", job)
    script = Path(__file__).resolve()
    command = [sys.executable, str(script), "worker", "--job", str(folder / "job.json"),
               "--out", str(folder)]
    with (folder / "supervisor.stdout.log").open("xb") as stdout, \
            (folder / "supervisor.stderr.log").open("xb") as stderr:
        supervisor = subprocess.Popen(
            command, cwd=script.parent, stdin=subprocess.DEVNULL, stdout=stdout,
            stderr=stderr, close_fds=True, creationflags=subprocess.CREATE_NO_WINDOW,
        )
    persist(folder / "supervisor-launch.json", {
        "started_utc": now(), "pid": supervisor.pid, "command": command,
        "script_sha256": hashlib.sha256(script.read_bytes()).hexdigest(),
        "status": "supervisor started; final-process.json is child exit evidence",
    })
    return supervisor


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("launch", "worker"))
    parser.add_argument("--job", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("Windows process handles and hidden launch are required")
    job = json.loads(args.job.read_text(encoding="utf-8"))
    if args.mode == "launch":
        launch_job(job, args.out)
    else:
        run_job(job, args.out)


if __name__ == "__main__":
    main()
