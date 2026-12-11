#!/usr/bin/env python3
"""Focused contract tests for the saved demo proof verifier."""
import copy
import sqlite3
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import verify_demo as v


class ProofTests(unittest.TestCase):
    def setUp(self):
        sha = 'a' * 40
        lines = ['PUSH main', f'remote: {v.REMOTE}', f'commit: {sha}']
        self.state = {
            'mode': 'usb', 'live': {'gh_repo': v.REPO, 'github_synced': True},
            'kev_endpoint': v.KEV_ENDPOINT, 'server_id': '1' * 32, 'revision': 1,
            'busy': True, 'pending': True, 'action': 'opencode', 'armed': True,
            'device_connected': True, 'agent': {'active_call': 'git-push', 'run_id': '2' * 32},
            'policy_mode': 'lease_kev', 'kev': {'source': 'KevLive', 'floor': 'T2',
                'tier': 'T3', 'verdict': 'escalate', 'risk_percent': 100},
            'prompt': {'host_claimed_tier': 'T3', 'challenge_id': 'git-' + '3' * 64,
                'lines': [line[i:i + 32] for line in lines for i in range(0, len(line), 32)]},
        }
        self.review = v.capture_review(self.state)
        self.end = copy.deepcopy(self.state)
        self.end.update(revision=2, busy=False, pending=False)
        self.end['agent']['gateway_calls'] = [{'method': 'git-push', 'status': 'COMPLETED',
            'challenge_id': self.review['challenge_id'], 'commit': sha}]
        self.end['github'] = {'live': True, 'branch': v.BRANCH, 'challenge_id': self.review['challenge_id'],
            'commit': sha, 'commit_url': f'https://github.com/{v.REPO}/commit/{sha}'}
        self.end['audit'] = {'verified_rows': 1, 'head_hash': '4' * 64}

    def test_completed_result_and_mismatches(self):
        self.assertEqual(v.review_result(self.end, self.review), (1, '4' * 64))
        for field in ('server_id', 'revision'):
            bad = copy.deepcopy(self.end)
            bad[field] = self.state[field]
            if field == 'server_id': bad[field] = 'f' * 32
            with self.subTest(field=field), self.assertRaises(v.ProofError):
                v.review_result(bad, self.review)
        for field in ('challenge_id', 'commit'):
            bad = copy.deepcopy(self.end)
            bad['github'][field] = 'f' * 40
            with self.subTest(field=field), self.assertRaises(v.ProofError):
                v.review_result(bad, self.review)
        bad = copy.deepcopy(self.end)
        bad['agent']['run_id'] = 'f' * 32
        with self.assertRaises(v.ProofError): v.review_result(bad, self.review)

    def test_legacy_recordings_require_opt_in(self):
        del self.state['agent']['run_id']
        with self.assertRaises(v.ProofError): v.capture_review(self.state)
        self.assertIsNone(v.capture_review(self.state, allow_legacy_run_id=True)['agent_run_id'])

    def test_start_requires_idle_and_noop_is_rejected(self):
        idle = copy.deepcopy(self.state)
        idle.update(busy=False, pending=False, action=None, agent={})
        with patch.object(v, 'dashboard_state', side_effect=[idle, idle]), \
             patch.object(v, 'github_sha', return_value='b' * 40):
            self.assertEqual(v.prepare_live(8787)[0], 'b' * 40)
        with patch.object(v, 'dashboard_state', return_value=self.state), \
             patch.object(v, 'github_sha') as github:
            with self.assertRaises(v.ProofError): v.prepare_live(8787)
            github.assert_not_called()
        with patch.object(v, 'dashboard_state', side_effect=[idle, self.state]), \
             patch.object(v, 'github_sha', return_value='b' * 40):
            with self.assertRaises(v.ProofError): v.prepare_live(8787)
        v.check_git_change('b' * 40, self.review['commit'])
        with self.assertRaises(v.ProofError): v.check_git_change(self.review['commit'], self.review['commit'])

    def test_review_rejects_changed_commit_and_missing_live_kev(self):
        bad = copy.deepcopy(self.state)
        bad['prompt']['lines'][0] = 'PUSH other'
        with self.assertRaises(v.ProofError): v.capture_review(bad)
        bad = copy.deepcopy(self.state)
        bad['kev']['source'] = 'offline'
        with self.assertRaises(v.ProofError): v.capture_review(bad)

    def test_audit_checks_escalated_requested_tier_and_rejects_forgery(self):
        pin = '02' + 'a' * 64
        with tempfile.TemporaryDirectory() as d:
            db = Path(d) / 'audit.db'
            with sqlite3.connect(db) as con:
                con.execute('CREATE TABLE audit_log (challenge_id, kind, decision, host_claimed_tier, effective_tier, signed_digest_hex, signer_pubkey_hex, entry_hash)')
                con.execute('CREATE TABLE gateway_events (challenge_id, action_hash, decision, verified, reason)')
                con.execute('INSERT INTO audit_log VALUES (?, ?, ?, ?, ?, ?, ?, ?)',
                    (self.review['challenge_id'], 'tool_call', 'ALLOW', 'T2', 'T3', self.review['action_digest'], pin, '4' * 64))
                con.execute('INSERT INTO gateway_events VALUES (?, ?, ?, ?, ?)',
                    (self.review['challenge_id'], self.review['action_digest'], 'ALLOW', 1, 'approved'))
            with patch.object(v.subprocess, 'run') as run:
                run.return_value.returncode = 0
                self.assertEqual(v.verify_audit(db, Path('/proxy'), pin, self.review, 1, '4' * 64)['effective_tier'], 'T3')
                with sqlite3.connect(db) as con: con.execute("UPDATE audit_log SET host_claimed_tier = 'T3'")
                with self.assertRaises(v.ProofError): v.verify_audit(db, Path('/proxy'), pin, self.review, 1, '4' * 64)
                with sqlite3.connect(db) as con: con.execute("UPDATE audit_log SET host_claimed_tier = 'T2', effective_tier = 'T2'")
                with self.assertRaises(v.ProofError): v.verify_audit(db, Path('/proxy'), pin, self.review, 1, '4' * 64)
                with sqlite3.connect(db) as con: con.execute("UPDATE audit_log SET effective_tier = 'T3', signed_digest_hex = ?", ('f' * 64,))
                with self.assertRaises(v.ProofError): v.verify_audit(db, Path('/proxy'), pin, self.review, 1, '4' * 64)
                run.return_value.returncode = 1
                with self.assertRaises(v.ProofError): v.verify_audit(db, Path('/proxy'), pin, self.review, 1, '4' * 64)


if __name__ == '__main__':
    unittest.main()
