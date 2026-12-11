#!/usr/bin/env python3
"""Verify the live OpenCode Git push from a trusted Mission Control session."""

import argparse
from contextlib import closing
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time


REPO = "epicexcelsior/signet-demo"
BRANCH = "main"
REMOTE = f"https://github.com/{REPO}.git"
KEV_ENDPOINT = "http://127.0.0.1:8009"
SHA = re.compile(r"[0-9a-f]{40}")
DIGEST = re.compile(r"[0-9a-f]{64}")
SESSION_ID = re.compile(r"[0-9a-f]{32}")
MAX_SNAPSHOT_BYTES = 1024 * 1024


class ProofError(Exception):
    pass


def require(condition, message):
    if not condition:
        raise ProofError(message)


def section(data, name):
    value = data.get(name)
    return value if isinstance(value, dict) else {}


def matches(pattern, value):
    return isinstance(value, str) and pattern.fullmatch(value) is not None


def parse_snapshot(raw):
    require(len(raw) <= MAX_SNAPSHOT_BYTES, "Dashboard state exceeds 1 MiB. Use a fresh demo playground.")
    value = json.loads(raw)
    require(isinstance(value, dict), "Dashboard state must be a JSON object.")
    return value


def dashboard_state(port):
    try:
        with closing(http.client.HTTPConnection("127.0.0.1", port, timeout=3)) as connection:
            connection.request("GET", "/api/state")
            response = connection.getresponse()
            require(response.status == 200, "Dashboard rejected GET /api/state. Check the Mission Control port.")
            return parse_snapshot(response.read(MAX_SNAPSHOT_BYTES + 1))
    except (OSError, http.client.HTTPException) as error:
        raise ProofError("Dashboard unavailable. Check that Mission Control is running on the selected port.") from error


def read_snapshot(path):
    with path.open("rb") as snapshot:
        return parse_snapshot(snapshot.read(MAX_SNAPSHOT_BYTES + 1))


def check_dashboard(state):
    live = section(state, "live")
    require(state.get("mode") == "usb", "Mission Control must use Dabao over USB.")
    require(live.get("gh_repo") == REPO and live.get("github_synced") is True,
            f"Start Mission Control with live GitHub synchronization enabled for {REPO}.")
    require(state.get("kev_endpoint") == KEV_ENDPOINT, f"Start Mission Control with --kev-url {KEV_ENDPOINT}.")
    require(matches(SESSION_ID, state.get("server_id")) and type(state.get("revision")) is int,
            "Dashboard session ID or revision is missing.")


def is_git_review(state):
    return (state.get("busy") is True and state.get("pending") is True
            and state.get("action") == "opencode" and section(state, "agent").get("active_call") == "git-push")


def capture_review(state, allow_legacy_run_id=False):
    from Cryptodome.Hash import keccak

    check_dashboard(state)
    require(is_git_review(state), "Capture a pending git-push from Run OpenCode Agent.")
    require(state.get("armed") is True and state.get("device_connected") is True,
            "Dabao must be connected and armed while the Git review is pending.")
    kev = section(state, "kev")
    prompt = section(state, "prompt")
    require(state.get("policy_mode") == "lease_kev" and kev.get("source") == "KevLive",
            "Kev did not answer this Git request. Check the local Kev server and Smart (Kev) mode.")
    requested = kev.get("tier")
    require(kev.get("floor") == "T2" and requested in ("T2", "T3")
            and prompt.get("host_claimed_tier") == requested,
            "The Git review must preserve the T2 policy floor and match the tier requested after Kev.")
    challenge = prompt.get("challenge_id")
    require(isinstance(challenge, str) and challenge.startswith("git-") and matches(DIGEST, challenge[4:]),
            "The pending Git challenge ID is invalid.")
    agent_id = section(state, "agent").get("run_id")
    require(matches(SESSION_ID, agent_id) or (allow_legacy_run_id and agent_id is None),
            "The OpenCode run ID is missing or invalid. For a trusted recording made before run IDs existed, pass --allow-legacy-run-id.")

    # Git review summaries are wrapped by gateway::wrap_review_line at 32 characters.
    lines = prompt.get("lines")
    require(isinstance(lines, list) and all(isinstance(line, str) for line in lines), "Git review pages are missing.")
    sha = "".join(lines[-2:]).removeprefix("commit: ")
    require(matches(SHA, sha), "The review must display the entire 40-character commit SHA.")
    summary = [f"PUSH {BRANCH}", f"remote: {REMOTE}", f"commit: {sha}"]
    expected_lines = [line[start:start + 32] for line in summary for start in range(0, len(line), 32)]
    require(lines == expected_lines, f"The review must request a normal push to {REPO} on {BRANCH}.")
    canonical = json.dumps(["SIGNET_GIT_PUSH_V1", REMOTE, BRANCH, False, sha], separators=(",", ":"))
    action_digest = keccak.new(digest_bits=256, data=canonical.encode()).hexdigest()

    verdict = kev.get("verdict")
    risk = kev.get("risk_percent")
    require(verdict in ("allow", "review", "escalate", "block") and type(risk) is int and 0 <= risk <= 100,
            "Kev's recorded verdict or risk score is invalid.")
    return {
        "server_id": state["server_id"],
        "revision": state["revision"],
        "agent_run_id": agent_id,
        "challenge_id": challenge,
        "commit": sha,
        "action_digest": action_digest,
        "kev": {"source": "KevLive", "verdict": verdict, "risk_percent": risk, "floor": "T2", "requested_tier": requested},
    }


def review_result(state, review):
    check_dashboard(state)
    require(state["server_id"] == review["server_id"] and state["revision"] > review["revision"],
            "The completed result must follow the review in the same dashboard session.")
    agent = section(state, "agent")
    require(state.get("action") == "opencode" and agent.get("run_id") == review["agent_run_id"]
            and state.get("busy") is False and state.get("pending") is False,
            "Wait for the captured OpenCode run to finish. Keep its result visible.")
    sha = review["commit"]
    challenge = review["challenge_id"]
    github = section(state, "github")
    calls = agent.get("gateway_calls")
    require(isinstance(calls, list) and any(
        isinstance(call, dict) and call.get("method") == "git-push" and call.get("status") == "COMPLETED"
        and call.get("challenge_id") == challenge and call.get("commit") == sha for call in calls
    ), "OpenCode did not complete the captured Git request. Check the gateway result and the physical decision.")
    require(github.get("live") is True and github.get("branch") == BRANCH and github.get("challenge_id") == challenge
            and github.get("commit") == sha and github.get("commit_url") == f"https://github.com/{REPO}/commit/{sha}",
            "The live GitHub result does not match the reviewed challenge, repository, branch and SHA.")
    audit = section(state, "audit")
    count = audit.get("verified_rows")
    head = audit.get("head_hash")
    require(type(count) is int and count > 0 and matches(DIGEST, head),
            "The completed dashboard state has no verified audit checkpoint.")
    return count, head


def verify_audit(db, proxy, pin, review, count, head):
    require(db.is_file(), "Missing audit.db. Use the same --playground as Mission Control.")
    with tempfile.TemporaryDirectory(prefix="signet-verify-") as directory:
        snapshot = Path(directory) / "audit.db"
        with closing(sqlite3.connect(db.resolve().as_uri() + "?mode=ro", uri=True, timeout=3)) as source:
            with closing(sqlite3.connect(snapshot)) as destination:
                # Online backup includes committed WAL data and keeps the live database read-only.
                source.backup(destination)
                rows = destination.execute(
                    """SELECT kind, decision, host_claimed_tier, effective_tier, signed_digest_hex,
                              signer_pubkey_hex, entry_hash
                       FROM audit_log WHERE challenge_id = ?""",
                    (review["challenge_id"],),
                ).fetchall()
                event = destination.execute(
                    """SELECT action_hash, decision, verified, reason
                       FROM gateway_events WHERE challenge_id = ?""",
                    (review["challenge_id"],),
                ).fetchone()
                row_count = destination.execute("SELECT COUNT(*) FROM audit_log").fetchone()[0]
        require(row_count == count, "Audit row count differs from the dashboard checkpoint. Confirm the playground and wait for an idle run.")
        command = [str(proxy), "verify-log", "--db", str(snapshot), "--expected-pubkey", pin,
                   "--expected-head", head, "--expected-min-rows", str(count)]
        result = subprocess.run(command, capture_output=True, timeout=15, check=False)
        require(result.returncode == 0,
                f"Pinned verify-log failed (exit {result.returncode}). Check the Dabao pin and audit checkpoint.")
        require(len(rows) == 1, "The verified audit must contain exactly one receipt for the captured Git challenge.")
        kind, decision, floor, effective_tier, digest, signer, entry_hash = rows[0]
        require(kind == "tool_call" and decision == "ALLOW" and floor == review["kev"]["floor"] and signer == pin,
                "The matching audit row must record an ALLOW by the pinned Dabao signer at the captured policy floor.")
        require(effective_tier in ("T2", "T3") and effective_tier >= review["kev"]["requested_tier"],
                "The signed effective tier is below the tier requested after Kev.")
        require(digest == review["action_digest"], "The signed action digest does not bind the reviewed Git commit and destination.")
        require(event == (digest, "ALLOW", 1, "approved"), "The host gateway did not record successful consumption of this approval.")
        return {"decision": decision, "signer_pubkey": signer, "effective_tier": effective_tier,
                "audit_row_hash": entry_hash, "audit_head": head, "verified_audit_rows": count}


def github_sha():
    command = ["gh", "api", "--hostname", "github.com", "--method", "GET",
               f"repos/{REPO}/commits/{BRANCH}", "--jq", ".sha"]
    result = subprocess.run(command, capture_output=True, timeout=20, check=False,
                            env={**os.environ, "GH_PROMPT_DISABLED": "1"})
    require(result.returncode == 0, "Independent GitHub read failed. Check gh authentication and repository access.")
    sha = result.stdout.decode("ascii").strip()
    require(matches(SHA, sha), "GitHub did not return a 40-character SHA for main.")
    return sha


def prepare_live(port):
    state = dashboard_state(port)
    check_dashboard(state)
    require(state.get("busy") is False and state.get("pending") is False,
            "Mission Control must be idle before reading the starting GitHub SHA.")
    before = github_sha()
    after = dashboard_state(port)
    check_dashboard(after)
    require(after.get("busy") is False and after.get("pending") is False
            and after["server_id"] == state["server_id"] and after.get("action") == state.get("action")
            and section(after, "agent").get("run_id") == section(state, "agent").get("run_id"),
            "Mission Control changed while reading GitHub. Start a fresh proof from idle.")
    return before, after


def check_git_change(before, after):
    require(matches(SHA, before), "Starting GitHub SHA must be a 40-character lowercase SHA.")
    require(before != after, f"The approved commit {after} equals the starting GitHub SHA; this push is a no-op.")


def wait_for_review(port, deadline, initial):
    print("Waiting for OpenCode's Git review. Select Run OpenCode Agent in Mission Control.", file=sys.stderr)
    observed_run = False
    while time.monotonic() < deadline:
        state = dashboard_state(port)
        require(state.get("server_id") == initial["server_id"], "Mission Control restarted during this proof. Start a fresh run.")
        if is_git_review(state):
            review = capture_review(state)
            require(review["agent_run_id"] != section(initial, "agent").get("run_id"),
                    "The Git review belongs to an earlier OpenCode run. Start a fresh proof.")
            return review
        if state.get("busy") is True and state.get("action") == "opencode":
            observed_run = True
        if observed_run and state.get("busy") is False:
            raise ProofError("OpenCode finished before a Git review was captured. Inspect its trace and retry with a fresh request.")
        time.sleep(0.25)
    raise ProofError("Timed out waiting for an OpenCode Git review. Inspect OpenCode's gateway trace.")


def wait_for_result(port, deadline, review):
    while time.monotonic() < deadline:
        state = dashboard_state(port)
        require(state.get("server_id") == review["server_id"], "Mission Control restarted during this proof. Start a fresh run.")
        require(state.get("action") == "opencode" and section(state, "agent").get("run_id") == review["agent_run_id"],
                "The captured OpenCode run was replaced. Start a fresh proof.")
        if state.get("busy") is False:
            return state
        time.sleep(0.25)
    raise ProofError("OpenCode did not finish in time. Finish any pending review and inspect its trace.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--playground", type=Path, required=True, help="Mission Control playground containing audit.db")
    parser.add_argument("--expected-pubkey", required=True, help="trusted compressed Dabao signer pin")
    parser.add_argument("--proxy", type=Path, default=Path("target/release/signet-proxy"), help="built signet-proxy binary")
    parser.add_argument("--port", type=int, default=8787, help="Mission Control loopback port")
    parser.add_argument("--timeout", type=int, default=360, help="seconds to watch the demo")
    parser.add_argument("--review", type=Path, help="saved trusted dashboard state from the pending Git review")
    parser.add_argument("--result", type=Path, help="saved trusted dashboard state from the completed run")
    parser.add_argument("--before-sha", help="operator-recorded GitHub branch SHA before a saved run")
    parser.add_argument("--allow-legacy-run-id", action="store_true", help="accept older trusted recordings without an OpenCode run ID; run correlation is weaker")
    args = parser.parse_args()
    if bool(args.review) != bool(args.result):
        parser.error("saved verification requires both --review and --result")
    if bool(args.review) != bool(args.before_sha):
        parser.error("saved verification requires --before-sha; live verification reads GitHub itself")
    if not 1 <= args.port <= 65535 or args.timeout < 1:
        parser.error("use a valid TCP port and a positive timeout")

    try:
        pin = args.expected_pubkey.lower().removeprefix("0x")
        require(matches(re.compile(r"0[23][0-9a-f]{64}"), pin), "Pass the trusted compressed Dabao signer public key.")
        proxy = args.proxy.resolve()
        require(os.access(proxy, os.X_OK) and proxy.is_file(), "Build signet-proxy or pass its executable path with --proxy.")
        require(shutil.which("gh") is not None, "Install the GitHub CLI to check the branch independently.")
        deadline = time.monotonic() + args.timeout
        require(not args.allow_legacy_run_id or (args.review and args.result),
                "--allow-legacy-run-id requires both saved --review and --result snapshots.")
        if args.review:
            before_sha = args.before_sha
            before_source = "operator-provided"
            review = capture_review(read_snapshot(args.review), args.allow_legacy_run_id)
        else:
            before_sha, initial = prepare_live(args.port)
            before_source = "independent GitHub read before run"
            print(f"Starting GitHub {BRANCH} SHA: {before_sha}.", file=sys.stderr)
            review = wait_for_review(args.port, deadline, initial)
        check_git_change(before_sha, review["commit"])
        print(f"Captured {review['challenge_id']} for {REPO} {BRANCH} at {review['commit']}.", file=sys.stderr)
        if review["agent_run_id"]:
            print(f"OpenCode run {review['agent_run_id']}.", file=sys.stderr)
        else:
            print("Legacy recording: OpenCode run identity cannot be independently correlated.", file=sys.stderr)
        kev = review["kev"]
        print(f"KevLive {kev['verdict']}, risk {kev['risk_percent']}%. Policy floor T2, requested {kev['requested_tier']}.",
              file=sys.stderr)
        if not args.result:
            print("Confirm Kev served the request and compare the Git review on Dabao before physical approval. Deny a later alert.",
                  file=sys.stderr)
        state = read_snapshot(args.result) if args.result else wait_for_result(args.port, deadline, review)
        count, head = review_result(state, review)
        receipt = verify_audit(args.playground / "audit.db", proxy, pin, review, count, head)
        head_sha = github_sha()
        require(head_sha == review["commit"], f"GitHub main returned {head_sha}, but the approved commit was {review['commit']}.")
        print(json.dumps({"result": "VERIFIED", "review": review, "receipt": receipt,
                          "github": {"repo": REPO, "branch": BRANCH, "before_sha": before_sha,
                                     "before_source": before_source, "sha": head_sha,
                                     "commit_url": f"https://github.com/{REPO}/commit/{head_sha}"}}, indent=2))
    except ProofError as error:
        print(f"Proof failed. {error}", file=sys.stderr)
        return 1
    except ImportError:
        print("Proof failed. Install the project's PyCryptodomex dependency for Keccak-256.", file=sys.stderr)
        return 1
    except (OSError, ValueError, sqlite3.Error, subprocess.TimeoutExpired) as error:
        print(f"Proof failed. Could not read or verify evidence ({type(error).__name__}). Check the snapshot files, audit database and CLI tools.",
              file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        print("Proof interrupted.", file=sys.stderr)
        return 130
    return 0


if __name__ == "__main__":
    sys.exit(main())
