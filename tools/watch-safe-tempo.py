"""Read-only progress reader for constrained ES or feasible-incumbent search.

Usage:
  python -I tools/watch-safe-tempo.py RUN_DIR [--supervisor-dir DIR]
         [--campaign-generations N] [--chunk-size N]
         [--watch [--interval SECONDS] [--max-polls N]]

RUN_DIR is the safe_tempo output directory itself, or a run directory holding
it as safe_tempo/ or training/safe_tempo/. The default prints one snapshot and
exits. This tool only reads: it never writes, launches, deletes or rewrites
any checkpoint, and it uses only the standard library.

Files read (written by crates/ach-train/src/safe_tempo.rs): safe-tempo-
progress.json (primary), safe-tempo-checkpoint.json (cross-check/fallback) and
append-only safe-tempo-history.jsonl. Optional supervisor directory: its
final-process.json (tools/supervise-training.py) is the only exit evidence.
Watch ends at that receipt or the current chunk target; neither qualifies a policy.

Honesty rules enforced here: a process exit, a reached generation or a zero
ETA is never reported as success; the target in the files is the CURRENT run or
resume chunk, not the campaign; raw-development-best is diagnostic only; no
timestamp is invented (a single snapshot has no ETA; watch mode uses this
tool's own monotonic clock between observations).
"""
import argparse
import collections
import datetime
import json
import ntpath
from pathlib import Path
import sys
import time

PROGRESS = "safe-tempo-progress.json"
CHECKPOINT = "safe-tempo-checkpoint.json"
HISTORY = "safe-tempo-history.jsonl"
KNOWN_FILES = (PROGRESS, CHECKPOINT, HISTORY)
MODE = "safe_tempo_v1"
STAMP_KEYS = ("timestamp_utc", "finished_utc", "observed_utc", "time_utc",
              "wall_clock_utc", "updated_utc")
U64_MAX = 2 ** 64 - 1
RATE_WINDOW = 6
MIN_INTERVAL, MAX_INTERVAL = 1.0, 3600.0


# ---------------------------------------------------------------- reading
def read_json(path):
    """Return (object, problem). problem is None only for a JSON object."""
    last = None
    for attempt in range(2):  # tolerate one atomic-replace window
        try:
            raw = Path(path).read_bytes()
        except FileNotFoundError:
            return None, "missing"
        except OSError as error:
            last = "unreadable (%s)" % error.__class__.__name__
        else:
            if not raw.strip():
                last = "empty (partial write?)"
            else:
                try:
                    value = json.loads(raw.decode("utf-8"))
                except (ValueError, UnicodeDecodeError) as error:
                    last = "malformed JSON (%s)" % str(error)[:60]
                else:
                    if isinstance(value, dict):
                        return value, None
                    return None, "not a JSON object"
        if attempt == 0:
            time.sleep(0.05)
    return None, last


def read_history(path):
    """Return (rows, bad_lines, problem). A torn final line is tolerated."""
    try:
        raw = Path(path).read_bytes()
    except FileNotFoundError:
        return [], 0, "missing"
    except OSError as error:
        return [], 0, "unreadable (%s)" % error.__class__.__name__
    rows, bad = [], 0
    for line in raw.decode("utf-8", errors="replace").splitlines():
        if not line.strip():
            continue
        try:
            value = json.loads(line)
        except ValueError:
            bad += 1
            continue
        if isinstance(value, dict):
            rows.append(value)
        else:
            bad += 1
    return rows, bad, None


def locate(run_dir):
    """Find the directory holding the safe-tempo files, or None."""
    base = Path(run_dir)
    for candidate in (base, base / "safe_tempo", base / "training" / "safe_tempo"):
        if any((candidate / name).exists() for name in KNOWN_FILES):
            return candidate
    return None


def as_int(value):
    if isinstance(value, int) and not isinstance(value, bool) and value >= 0:
        return value
    return None


def parse_stamp(row):
    """Epoch seconds from a recognised wall-clock field, else None."""
    for key in STAMP_KEYS:
        value = row.get(key)
        if isinstance(value, str):
            try:
                stamp = datetime.datetime.fromisoformat(value.replace("Z", "+00:00"))
            except ValueError:
                continue
            if stamp.tzinfo is None:
                stamp = stamp.replace(tzinfo=datetime.timezone.utc)
            return stamp.timestamp()
    return None


# --------------------------------------------------------------- snapshot
def scenario_identity(path):
    """Match Windows canonical receipts, extended prefixes and path aliases."""
    text = str(path).replace("/", "\\")
    if text.startswith("\\\\?\\UNC\\"):
        text = "\\\\" + text[8:]
    elif text.startswith("\\\\?\\"):
        text = text[4:]
    # resolve existing native files to account for filesystem aliases too.
    try:
        native = Path(text)
        if native.exists():
            text = str(native.resolve())
    except (OSError, ValueError):
        pass
    return ntpath.normcase(ntpath.abspath(ntpath.normpath(text)))


def configured_case_count(config):
    train, dev = config.get("train"), config.get("development")
    seeds, dev_seeds = config.get("seeds"), config.get("development_seeds")
    if not all(isinstance(v, list) for v in (train, dev, seeds, dev_seeds)):
        return None
    overrides = config.get("scenario_seed_overrides") or {}
    if not isinstance(overrides, dict) or not all(isinstance(v, list) for v in overrides.values()):
        return None
    overrides = {scenario_identity(path): values for path, values in overrides.items()}
    return sum(len(overrides.get(scenario_identity(path), defaults))
               for paths, defaults in ((train, seeds), (dev, dev_seeds)) for path in paths)


def checkpoint_generation(checkpoint):
    search = checkpoint.get("search_state")
    if isinstance(search, dict):
        return as_int(search.get("generation"))
    es = checkpoint.get("es")
    return as_int(es.get("generation")) if isinstance(es, dict) else None


def load_snapshot(directory):
    """Build a plain dict describing the run; never raises for bad input."""
    snap = {"dir": str(directory) if directory else None, "problems": [],
            "notes": [], "status": "pending", "source": None}
    if directory is None:
        snap["problems"].append("no safe-tempo files found yet")
        return snap
    base = Path(directory)
    progress, p_err = read_json(base / PROGRESS)
    checkpoint, c_err = read_json(base / CHECKPOINT)
    history, bad_lines, h_err = read_history(base / HISTORY)
    snap["history_entries"] = len(history)
    if bad_lines:
        snap["notes"].append("%d unreadable history line(s) skipped (torn append?)" % bad_lines)

    record, source = None, None
    if progress is not None:
        record, source = progress, PROGRESS
    elif checkpoint is not None:
        record, source = dict(checkpoint), CHECKPOINT
        record["generation"] = checkpoint_generation(checkpoint)
    elif history:
        record, source = history[-1], HISTORY + " (last line)"
    if progress is None:
        snap["problems"].append("%s: %s" % (PROGRESS, p_err))
    if checkpoint is None:
        snap["problems"].append("%s: %s" % (CHECKPOINT, c_err))
    if h_err:
        snap["problems"].append("%s: %s" % (HISTORY, h_err))
    if record is None:
        snap["status"] = "pending" if all(
            e in (None, "missing") for e in (p_err, c_err)) else "error"
        return snap
    if source != PROGRESS:
        snap["notes"].append("progress file unavailable; showing %s" % source)
    snap["source"] = source

    config = record.get("config") if isinstance(record.get("config"), dict) else {}
    safe_key = record.get("safe_key") if isinstance(record.get("safe_key"), dict) else {}
    center = record.get("last_center_key") if isinstance(record.get("last_center_key"), dict) else {}
    snap.update({
        "mode": record.get("mode"),
        "generation": as_int(record.get("generation")),
        "target": as_int(config.get("generations")),
        "population": as_int(config.get("population")),
        "reference_episodes": as_int(record.get("reference_episodes")),
        "config": config,
        "safe_generation": as_int(record.get("safe_generation")),
        "safe_key": safe_key,
        "base_ticks": as_int(record.get("base_tick_sum")),
        "center_key": center,
        "population_keys": [k for k in (record.get("last_population_keys") or [])
                            if isinstance(k, dict)],
        "episodes": as_int(record.get("completed_episodes")),
        "native_ticks": as_int(record.get("native_ticks")),
        "candidate_evaluations": as_int(record.get("candidate_evaluations")),
        "center_evaluations": as_int(record.get("center_evaluations")),
        "raw_score": record.get("raw_development_best_score"),
        "raw_generation": as_int(record.get("raw_development_best_generation")),
        "data_usage": record.get("data_usage"),
        "research_only": record.get("research_only") is True or (checkpoint or {}).get("research_only") is True,
        "search": config.get("safe_search") if isinstance(config.get("safe_search"), dict) else None,
        "has_feasible_incumbent": key_feasible(safe_key) and record.get("has_feasible_incumbent") is not False,
    })
    required = {"generation": "generation", "target": "config.generations",
                "population": "config.population",
                "reference_episodes": "reference_episodes",
                "base_ticks": "base_tick_sum", "episodes": "completed_episodes"}
    missing = [name for key, name in required.items() if snap[key] is None]
    if as_int(safe_key.get("timing_ticks")) is None:
        missing.append("safe_key.timing_ticks")
    if missing:
        snap["status"] = "error"
        snap["problems"].append("required field(s) missing/invalid: " + ", ".join(missing))
        return snap
    snap["status"] = "ok"
    guarded = record.get("last_reference_guarded_proposals")
    if guarded is not None:
        guarded = as_int(guarded)
        if guarded is None or guarded > snap["population"]:
            snap["notes"].append(
                "WARNING: invalid last_reference_guarded_proposals; expected an integer within the population")
        else:
            snap["last_reference_guarded_proposals"] = guarded
    if snap["mode"] != MODE:
        snap["notes"].append("unexpected mode %r (expected %r); fields may not apply"
                             % (snap["mode"], MODE))

    # Work derived from the real counts, never fixed assumptions.
    cases = snap["reference_episodes"]
    snap["centers_per_generation"] = 0 if snap["search"] is not None else 1
    per_generation = (snap["population"] + snap["centers_per_generation"]) * cases
    snap["cases"] = cases
    snap["per_generation_episodes"] = per_generation
    snap["expected_episodes"] = cases + snap["generation"] * per_generation
    snap["remaining_generations"] = max(snap["target"] - snap["generation"], 0)
    snap["remaining_episodes"] = snap["remaining_generations"] * per_generation
    configured = configured_case_count(config)
    if configured is not None:
        if configured != cases:
            snap["notes"].append(
                "WARNING: config implies %d cases but reference_episodes is %d" % (configured, cases))
    rows = record.get("safe_rows")
    if isinstance(rows, list) and rows and len(rows) != cases:
        snap["notes"].append(
            "WARNING: safe_rows has %d rows but reference_episodes is %d" % (len(rows), cases))
    if snap["episodes"] != snap["expected_episodes"]:
        snap["notes"].append(
            "WARNING: counted episodes %d != expected %d (reference once + generation x (population+%d) x cases)"
            % (snap["episodes"], snap["expected_episodes"], snap["centers_per_generation"]))
    expected_candidates = snap["generation"] * snap["population"]
    if snap["candidate_evaluations"] is not None and snap["candidate_evaluations"] != expected_candidates:
        snap["notes"].append("WARNING: candidate evaluations %d != expected %d"
                             % (snap["candidate_evaluations"], expected_candidates))
    expected_centers = snap["generation"] * snap["centers_per_generation"]
    if snap["center_evaluations"] is not None and snap["center_evaluations"] != expected_centers:
        snap["notes"].append("WARNING: center evaluations %d != expected %d"
                             % (snap["center_evaluations"], expected_centers))
    if snap["safe_generation"] is not None and snap["safe_generation"] > snap["generation"]:
        snap["notes"].append("WARNING: safe incumbent generation exceeds current generation")
    if not key_feasible(safe_key) and not config.get("allow_infeasible_reference"):
        snap["notes"].append("WARNING: safe incumbent key reports violations; the artifact contract is violated")

    # Cross-file skew is normal for a moment: checkpoint is written before
    # progress, and history is appended after progress.
    if checkpoint is not None and source == PROGRESS:
        ck_gen = checkpoint_generation(checkpoint)
        if ck_gen is not None and ck_gen != snap["generation"]:
            snap["notes"].append(
                "files momentarily differ: checkpoint generation %d vs progress %d (update in flight, or inconsistent if it persists)"
                % (ck_gen, snap["generation"]))
    if history:
        last = as_int(history[-1].get("generation"))
        if last is not None and last != snap["generation"]:
            snap["notes"].append(
                "history last generation %d vs progress %d (append lags progress by design; persistent skew would be inconsistent)"
                % (last, snap["generation"]))
    # Recent per-generation native ticks from adjacent history rows.
    deltas = []
    for earlier, later in zip(history, history[1:]):
        g0, g1 = as_int(earlier.get("generation")), as_int(later.get("generation"))
        t0, t1 = as_int(earlier.get("native_ticks")), as_int(later.get("native_ticks"))
        if None not in (g0, g1, t0, t1) and g1 == g0 + 1 and t1 >= t0:
            deltas.append(t1 - t0)
    snap["recent_ticks_per_generation"] = (
        sum(deltas[-5:]) / len(deltas[-5:]) if deltas else None)
    stamped = []
    for row in history:
        stamp = parse_stamp(row)
        e, t = as_int(row.get("completed_episodes")), as_int(row.get("native_ticks"))
        g = as_int(row.get("generation"))
        if None not in (stamp, e, t, g):
            stamped.append((stamp, g, e, t))
    snap["history_stamps"] = stamped[-RATE_WINDOW:]
    return snap


def key_feasible(key):
    return (key.get("case_violations") == 0 and key.get("excess_loss_units") == 0
            and key.get("casualty_violating_cases") == 0)


def read_supervisor(directory):
    """Describe final-process.json without inferring anything from absence."""
    base = Path(directory)
    info = {"dir": str(base), "state": "unknown", "lines": []}
    if not base.is_dir():
        info["state"] = "error"
        info["lines"].append("supervisor directory not found")
        return info
    final, err = read_json(base / "final-process.json")
    if final is None:
        start, _ = read_json(base / "start-process.json")
        if err == "missing":
            info["state"] = "no-exit-recorded"
            info["lines"].append(
                "exit: NOT RECORDED (no final-process.json). Absence is not an exit and not success; "
                "the child may still be running or supervision may have failed.")
            if start is not None:
                info["lines"].append("start receipt: pid %s, alive_when_checked=%s at %s"
                                     % (start.get("pid"), start.get("alive_when_checked"),
                                        start.get("checked_utc")))
        else:
            info["state"] = "error"
            info["lines"].append("final-process.json: %s (retry; exit unknown)" % err)
        return info
    info["final_recorded"] = True
    code = final.get("actual_exit_code")
    status = final.get("status")
    pid, when = final.get("pid"), final.get("finished_utc")
    if isinstance(code, bool) or not isinstance(code, int):
        info["state"] = "exit-unknown"
        info["lines"].append("exit: UNKNOWN (actual_exit_code=%r, status=%r); not success" % (code, status))
    elif code != 0:
        info["state"] = "failed"
        info["code"] = code
        info["lines"].append("exit: NONZERO, code %d (status=%r, pid %s, finished %s). The child process FAILED."
                             % (code, status, pid, when))
    else:
        info["state"] = "exit-zero"
        info["code"] = 0
        info["lines"].append("exit: code 0 (status=%r, pid %s, finished %s). This is the child process exit only; it does not mean the "
                             "chunk target or campaign was reached and is not policy qualification."
                             % (status, pid, when))
    if status != "exited":
        info["lines"].append("note: supervisor status is %r, not 'exited'" % (status,))
    if final.get("error"):
        info["lines"].append("supervisor error: %s" % str(final["error"])[:200])
    return info


# ------------------------------------------------------------------ rates
def rate_from_points(points):
    """points: [(seconds, generation, episodes, ticks)] oldest first."""
    if len(points) < 2:
        return None
    first, last = points[0], points[-1]
    span = last[0] - first[0]
    if span <= 0 or last[2] <= first[2]:
        return None
    return {"span": span, "generations": last[1] - first[1],
            "episodes_per_s": (last[2] - first[2]) / span,
            "ticks_per_s": (last[3] - first[3]) / span,
            "generations_per_s": (last[1] - first[1]) / span}


class RateTracker:
    """Observation-based recent rate for --watch (this tool's own clock)."""

    def __init__(self):
        self.points = collections.deque(maxlen=RATE_WINDOW)
        self.last_seen = None

    def add(self, now, snap):
        if snap.get("status") != "ok":
            return
        point = (now, snap["generation"], snap["episodes"], snap["native_ticks"] or 0)
        self.last_seen = now
        if self.points and point[2] < self.points[-1][2]:
            self.points.clear()  # restart/rollback: older samples are not comparable
        if not self.points or point[2] != self.points[-1][2]:
            self.points.append(point)

    def rate(self):
        return rate_from_points(list(self.points))

    def idle(self, now):
        return None if not self.points else now - self.points[-1][0]


# -------------------------------------------------------------- rendering
def fmt_int(value):
    return "n/a" if value is None else "{:,}".format(value)


def fmt_num(value):
    return "%.6g" % value if isinstance(value, float) else str(value)


def fmt_ticks(value):
    if value is None:
        return "n/a"
    return "unbounded (invalid clock sentinel)" if value >= U64_MAX else fmt_int(value)


def fmt_duration(seconds):
    seconds = int(round(seconds))
    hours, rest = divmod(seconds, 3600)
    minutes, secs = divmod(rest, 60)
    if hours:
        return "%dh%02dm" % (hours, minutes)
    if minutes:
        return "%dm%02ds" % (minutes, secs)
    return "%ds" % secs


def render(snap, supervisor=None, tracker=None, now=None, campaign=None, chunk_size=None):
    out = ["ACH safe-tempo progress (read-only)",
           "Directory: %s" % (snap.get("dir") or "(not found)")]
    status = snap["status"]
    if status != "ok":
        if status == "pending":
            out.append("State: PENDING - no usable progress yet; this is not a failure verdict by itself")
        else:
            out.append("State: ERROR - progress data unreadable or incomplete "
                       "(may be a transient atomic-update window; retry)")
        out.extend("  - " + p for p in snap["problems"])
        out.extend("  - " + n for n in snap["notes"])
        out.extend(render_supervisor(supervisor, snap))
        return "\n".join(out)

    config = snap["config"]
    gen, target = snap["generation"], snap["target"]
    out.append("State: OK (source: %s; history entries: %d)" % (snap["source"], snap["history_entries"]))
    optimizer = ("feasible incumbent search (%s)" % snap["search"].get("mode", "adaptive")
                 if snap["search"] is not None else "native ES with constraint-ranked ordinal fitness")
    out.append("Optimizer: %s, mode %s; population %s, sigma %s, "
               "learning rate %s, hidden %s, seed %s, workers %s"
               % (optimizer, snap["mode"], snap["population"], fmt_num(config.get("sigma")),
                  fmt_num(config.get("learning_rate")), config.get("hidden"),
                  config.get("seed"), config.get("workers")))
    if snap.get("data_usage"):
        out.append("Data: %s" % snap["data_usage"])
    pct = 100.0 * gen / target if target else 0.0
    out.append("Generation: %d / %d current-run target (%.1f%%)" % (gen, target, pct))
    if gen >= target:
        out.append("  The run/resume CHUNK target is reached in the files. That is a chunk boundary only: it is not "
                   "process exit, campaign completion, success or policy qualification.")
    else:
        out.append("  Chunk target not yet reached in the files; %d generation(s) remain (liveness is not inferred from files)."
                   % snap["remaining_generations"])
    if campaign is not None:
        out.append("Campaign (user-declared, not recorded in files): generation %d / %d; %s"
                   % (gen, campaign, "campaign generation count reached (still not qualification)"
                      if gen >= campaign else "%d generation(s) remain" % (campaign - gen)))
    else:
        out.append("Campaign: total is not recorded in the files; pass --campaign-generations N to compare.")
    if chunk_size:
        out.append("Chunk size %d: generation %d is %s a chunk boundary%s"
                   % (chunk_size, gen, "on" if gen > 0 and gen % chunk_size == 0 else "not on",
                      "" if campaign is None else "; campaign has %d chunk(s)" % -(-campaign // chunk_size)))

    safe = snap["safe_key"]
    best, base = safe.get("timing_ticks"), snap["base_ticks"]
    improvement = ""
    if base and base < U64_MAX and best is not None and best < U64_MAX:
        saved = base - best
        improvement = " (%s ticks %s, %.2f%% %s)" % (
            fmt_int(abs(saved)), "fewer" if saved >= 0 else "MORE", abs(100.0 * saved / base),
            "faster" if saved >= 0 else "slower")
    if snap["has_feasible_incumbent"]:
        out.append("Safe incumbent: generation %s, feasible; eligible (Raid/Withdraw) first-success ticks: baseline %s -> best eligible %s%s"
                   % (fmt_int(snap["safe_generation"]), fmt_ticks(base), fmt_ticks(best), improvement))
    else:
        out.append("No feasible policy yet / bootstrap: generation %s; case violations %s, excess loss units %s, casualty-violating cases %s; eligible ticks %s"
                   % (fmt_int(snap["safe_generation"]), safe.get("case_violations", "n/a"),
                      safe.get("excess_loss_units", "n/a"), safe.get("casualty_violating_cases", "n/a"), fmt_ticks(best)))
    if snap["has_feasible_incumbent"] and snap["safe_generation"] is not None:
        out.append("  generations since last safe improvement: %d" % (gen - snap["safe_generation"]))
    center = snap["center_key"]
    pop_keys = snap["population_keys"]
    center_label = ("Search center constraints (cached; no extra center evaluation)" if snap["search"] is not None
                    else "Current center constraint violations")
    center_line = center_label + ": case violations %s, excess loss units %s, casualty-violating cases %s (%s); eligible ticks %s" % (
        center.get("case_violations", "n/a"), center.get("excess_loss_units", "n/a"),
        center.get("casualty_violating_cases", "n/a"),
        "feasible" if key_feasible(center) else "NOT feasible", fmt_ticks(center.get("timing_ticks")))
    if base and base < U64_MAX and as_int(center.get("timing_ticks")) is not None and center["timing_ticks"] < U64_MAX:
        center_line += " (%+d vs baseline)" % (center["timing_ticks"] - base)
    out.append(center_line)
    if pop_keys:
        out.append("  last population: %d/%d candidates fully feasible"
                   % (sum(1 for k in pop_keys if key_feasible(k)), len(pop_keys)))
    if "last_reference_guarded_proposals" in snap:
        out.append("  last population under reference guard: %d/%d reference-preserving proposals; "
                   "existing per-case casualty caps and already-qualified cases retained; unresolved goals may remain"
                   % (snap["last_reference_guarded_proposals"], snap["population"]))

    out.append("Counted work: %s episodes, %s native ticks; candidate evaluations %s, center evaluations %s"
               % (fmt_int(snap["episodes"]), fmt_int(snap["native_ticks"]),
                  fmt_int(snap["candidate_evaluations"]), fmt_int(snap["center_evaluations"])))
    out.append("  derived: %d reference episode(s) once + %d generation(s) x (%d population + %d center) x %d cases = %s expected; %s"
               % (snap["reference_episodes"], gen, snap["population"], snap["centers_per_generation"], snap["cases"],
                  fmt_int(snap["expected_episodes"]),
                  "counted matches" if snap["episodes"] == snap["expected_episodes"] else "COUNTED DIFFERS"))
    if snap["recent_ticks_per_generation"] is not None:
        out.append("  recent native ticks per generation (history, last <=5): %s"
                   % fmt_int(int(round(snap["recent_ticks_per_generation"]))))
    if gen < target:
        out.append("  remaining to chunk target: %d generation(s) = %s episodes"
                   % (snap["remaining_generations"], fmt_int(snap["remaining_episodes"])))

    # Throughput and stage-scoped ETA from real wall-clock evidence only.
    rate, evidence = None, None
    stamps = snap.get("history_stamps") or []
    if len(stamps) >= 2:
        rate = rate_from_points([(s[0], s[1], s[2], s[3]) for s in stamps])
        evidence = "history wall-clock fields"
    if rate is None and tracker is not None:
        rate = tracker.rate()
        if rate is not None:
            evidence = ("observation deltas from this watch session over %s (poll granularity applies)"
                        % fmt_duration(rate["span"]))
    if rate is not None:
        out.append("Observed recent throughput (%s): %.4g generations/min, %.4g episodes/s, %s native ticks/s"
                   % (evidence, rate["generations_per_s"] * 60, rate["episodes_per_s"],
                      fmt_int(int(rate["ticks_per_s"]))))
        if gen >= target:
            out.append("ETA to chunk target: not applicable (target reached in files). This is not an exit or success signal.")
        else:
            eta = snap["remaining_episodes"] / rate["episodes_per_s"]
            out.append("ETA to current chunk target (%d): about %s (stage-scoped; excludes any later chunks; "
                       "files update once per generation so the in-flight generation is invisible)"
                       % (target, fmt_duration(eta)))
    else:
        reason = ("single snapshot: no wall-clock evidence, so no throughput or ETA is invented "
                  "(history has no timestamps; use --watch to measure observation deltas)"
                  if tracker is None else
                  "fewer than two distinct observations (no generation has completed since the watch began); "
                  "throughput and ETA unavailable")
        out.append("Throughput / ETA: unavailable - " + reason)
    if tracker is not None and now is not None and tracker.idle(now) is not None and tracker.idle(now) > 0:
        out.append("  last observed change %s ago" % fmt_duration(tracker.idle(now)))

    score = snap["raw_score"]
    artifact = ("safe-policy.json is feasible against recorded training constraints only; it is not qualified for deployment." if snap["has_feasible_incumbent"] else
                "No feasible artifact is available; search-policy.json is a bootstrap diagnostic only.")
    out.append("Raw development best: DIAGNOSTIC ONLY, possibly UNSAFE (may violate constraints; not the safe policy): "
               "score %s at generation %s. %s"
               % ("n/a" if not isinstance(score, (int, float)) else "%.6f" % score, fmt_int(snap["raw_generation"]), artifact))
    out.extend(render_supervisor(supervisor, snap))
    if snap.get("research_only"):
        out.append("Research-only run: all resulting policies are unqualified for deployment.")
    out.append("Policy qualification: NOT ASSESSED by this tool. Tick gains here are training-data (optimization) numbers, "
               "not held-out qualification.")
    out.extend("Note: " + n for n in snap["notes"])
    out.extend("Unavailable input: " + p for p in snap["problems"])
    return "\n".join(out)


def render_supervisor(info, snap):
    if info is None:
        return []
    out = ["Supervisor (%s):" % info["dir"]]
    out.extend("  " + line for line in info["lines"])
    if snap["status"] == "ok":
        reached = snap["generation"] >= snap["target"]
        if info["state"] == "exit-zero" and not reached:
            out.append("  NOTE: child exited 0 but the files show generation %d < chunk target %d; do not treat as complete."
                       % (snap["generation"], snap["target"]))
        if info["state"] == "failed" and reached:
            out.append("  NOTE: child exited nonzero although the files show the chunk target; the exit code is authoritative for the process.")
    return out


# -------------------------------------------------------------------- cli
def positive_int(text):
    value = int(text)
    if value < 1:
        raise argparse.ArgumentTypeError("must be >= 1")
    return value


def poll_interval(text):
    value = float(text)
    if not MIN_INTERVAL <= value <= MAX_INTERVAL:
        raise argparse.ArgumentTypeError("must be between %g and %g seconds" % (MIN_INTERVAL, MAX_INTERVAL))
    return value


def build_parser():
    parser = argparse.ArgumentParser(description="Read-only safe-tempo progress reader.")
    parser.add_argument("run_dir", type=Path, help="safe_tempo output directory, or a run directory containing it")
    parser.add_argument("--supervisor-dir", type=Path, help="directory holding the supervisor's final-process.json")
    parser.add_argument("--campaign-generations", type=positive_int,
                        help="declared total campaign generations (not recorded in files)")
    parser.add_argument("--chunk-size", type=positive_int, help="declared generations per chunk (for labeling, e.g. 32)")
    parser.add_argument("--watch", action="store_true", help="poll until chunk target, supervisor final record, Ctrl-C or --max-polls")
    parser.add_argument("--interval", type=poll_interval, default=10.0, help="watch poll seconds, 1..3600 (default 10)")
    parser.add_argument("--max-polls", type=positive_int, help="stop watching after N polls")
    return parser


def snapshot_once(args, tracker=None, now=None):
    snap = load_snapshot(locate(args.run_dir))
    if snap["dir"] is None:
        snap["notes"].append("looked in %s, safe_tempo/, training/safe_tempo/" % args.run_dir)
    supervisor = read_supervisor(args.supervisor_dir) if args.supervisor_dir else None
    text = render(snap, supervisor, tracker, now, args.campaign_generations, args.chunk_size)
    return snap, text


def watch(args, out=sys.stdout, sleep=time.sleep, clock=time.monotonic):
    tracker, previous, polls = RateTracker(), None, 0
    try:
        while True:
            now = clock()
            snap = load_snapshot(locate(args.run_dir))
            tracker.add(now, snap)
            supervisor = read_supervisor(args.supervisor_dir) if args.supervisor_dir else None
            marker = (snap["status"], snap.get("generation"), snap.get("episodes"),
                      supervisor.get("state") if supervisor else None)
            if marker != previous:
                text = render(snap, supervisor, tracker, now, args.campaign_generations, args.chunk_size)
                print(text, file=out)
                print("-" * 60, file=out)
            else:
                idle = tracker.idle(now)
                print("[no change] state=%s generation=%s%s" % (
                    snap["status"], snap.get("generation"),
                    "" if idle is None else ", last change %s ago" % fmt_duration(idle)), file=out)
            previous = marker
            out.flush()
            polls += 1
            if supervisor and supervisor.get("final_recorded"):
                print("watch ended: supervisor final process record; not policy qualification", file=out, flush=True)
                return supervisor.get("code", 1)
            if snap["status"] == "ok" and snap["generation"] >= snap["target"]:
                print("watch ended: chunk completed in files; process exit and campaign completion are not inferred; not policy qualification",
                      file=out, flush=True)
                return 0
            if args.max_polls and polls >= args.max_polls:
                return 0
            sleep(args.interval)
    except KeyboardInterrupt:
        print("watch ended by Ctrl-C; nothing was modified", file=out)
        return 0


def main(argv=None):
    args = build_parser().parse_args(argv)
    if args.watch:
        return watch(args)
    snap, text = snapshot_once(args)
    print(text)
    return 0 if snap["status"] == "ok" else 3


if __name__ == "__main__":
    sys.exit(main())
