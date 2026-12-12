#!/usr/bin/env python3
"""Tests for the public OpenCode receipt proof."""

import copy
import json
import subprocess
import sys
import unittest
from pathlib import Path

import verify_crypto_independent as verifier


class OpenCodeReceiptTests(unittest.TestCase):
    def setUp(self):
        self.fixture = json.loads(verifier.OPENCODE_RECEIPT.read_text(encoding="utf-8"))
        self.commit = self.fixture["host_action"]["commit"]
        self.other_commit = "a" * 40

    def run_verifier(self, *args):
        return subprocess.run(
            [sys.executable, "-B", str(Path(verifier.__file__).resolve()), *args],
            cwd=verifier.REPO_ROOT.parent,
            capture_output=True,
            text=True,
            timeout=5,
            check=False,
        )

    def test_recorded_action_and_automatic_tamper_check(self):
        result = self.run_verifier("--opencode-receipt")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"T2 ALLOW for {self.commit}", result.stdout)
        self.assertIn("rejected by receipt signature", result.stdout)

    def test_cli_commit_checks_and_exit_codes(self):
        result = self.run_verifier("--opencode-receipt", "--try-commit", self.commit)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn(f"Supplied commit {self.commit} verified", result.stdout)

        result = self.run_verifier("--opencode-receipt", "--try-commit", self.other_commit)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertIn(f"Git commit {self.other_commit} rejected by receipt signature", result.stderr)

        result = self.run_verifier("--opencode-receipt", "--try-commit", "abc123")
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("40 lowercase hex characters", result.stderr)

        result = self.run_verifier("--try-commit", self.commit)
        self.assertEqual(result.returncode, 2, result.stderr)
        self.assertIn("--try-commit requires --opencode-receipt", result.stderr)

    def test_rejects_changed_action_even_with_matching_digest(self):
        action = self.fixture["host_action"]
        action["commit"] = self.other_commit
        with self.assertRaisesRegex(verifier.CryptoVerificationError, "canonical Git action digest"):
            verifier.verify_opencode_receipt(self.fixture)

        canonical = json.dumps(
            ["SIGNET_GIT_PUSH_V1", action["remote"], action["branch"], action["force"], action["commit"]],
            separators=(",", ":"),
        )
        self.fixture["signed_receipt"]["signed_digest_hex"] = verifier.keccak256(
            canonical.encode("utf-8")
        ).hex()
        with self.assertRaises(verifier.ReceiptSignatureMismatch):
            verifier.verify_opencode_receipt(self.fixture)

    def test_rejects_changed_receipt_fields(self):
        cases = (
            ("signer_pubkey_hex", "02" + "a" * 64, "hardware signer pin"),
            ("decision", "DENY", "receipt decision"),
            ("policy_epoch", 3, "ECDSA verify_digest failed"),
            ("request_voice_steer", 0, "must be a boolean"),
            ("protocol_version", True, "must be an integer"),
        )
        for field, value, message in cases:
            with self.subTest(field=field):
                fixture = copy.deepcopy(self.fixture)
                fixture["signed_receipt"][field] = value
                with self.assertRaisesRegex(verifier.CryptoVerificationError, message):
                    verifier.verify_opencode_receipt(fixture)

    def test_rejects_ambiguous_json(self):
        with self.assertRaisesRegex(verifier.CryptoVerificationError, "duplicate JSON field"):
            json.loads('{"commit":"a","commit":"b"}', object_pairs_hook=verifier.unique_json_keys)


if __name__ == "__main__":
    unittest.main()
