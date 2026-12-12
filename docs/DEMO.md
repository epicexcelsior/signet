# Signet demo on CrossBar Dabao

On December 12 (CET), OpenCode read Issue #1 inside a Linux sandbox and prepared a one-file Git commit. Kev, a local risk assessment model, advised allow. The gateway kept T2 review. The operator dialed through all five OLED pages and held OK, then Dabao signed ALLOW. The gateway checked the pinned key and pushed the commit. A separate GitHub API read confirmed it on `main`. [GitHub commit `5bc8aeb`](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae) · [Signed receipt](evidence/opencode_github_receipt.json) · [Lab evidence](LAB_LOG.md#december-12-live-opencode-push) · [Current status](CONTEXT.md#active-stage-gate)

Verify the receipt from the checkout with `uv run --script scripts/verify_crypto_independent.py --opencode-receipt`. Use `--try-commit` to test the one-character change in the README. The signature binds the remote, branch, force flag and commit. The recorded run and independent GitHub read provide the review and delivery evidence. [Verification commands](../README.md#verify-the-recorded-approval-without-a-board)

## Submission film

The local `Signet-submission.mp4` runs 2:16.5. Its first 13 seconds show a December 11 dashboard-triggered T2 push through physical OK hold and OLED APPROVED. A 3.5-second title identifies the separate December 12 OpenCode run. The last two minutes present that approval and the separate local STOP test using captured USB OLED telemetry and host observations. [December 11 review still](hardware_photos/review.jpg) · [December 11 GitHub commit](https://github.com/epicexcelsior/signet-demo/commit/aa0bf3c9c383e2958914e40ec55812ea5d1b1722)

The 39.5-second `Signet-physical-proof.mp4` is a supplemental teaser. Local `Edit-notes.md` records source intervals and export checks. [Desk review](LAB_WEEKEND.md#desk-review)

## Source telemetry cut

`Signet.mp4` follows the December 12 OpenCode approval and a separate physical STOP test against a local scratch remote. The OLED playback decodes the captured 128 × 64 framebuffer bytes in SSD1309 page order. The review and STOP excerpts play at recorded speed. The STOP excerpt holds its final captured frame while the unchanged branch is shown.

| Time | Recorded story |
| --- | --- |
| 0:00–0:22 | The agent proposes an action; the trusted gateway waits for physical authorization. |
| 0:22–0:30 | Introduce the recorded run and its evidence. |
| 0:30–1:31.5 | Replay the captured OLED and input telemetry from idle through Kev assessment, T2 review, held OK and signed ALLOW. |
| 1:31.5–1:44 | Show the exact independently verified GitHub commit and retained receipt. The follow-up webhook block is identified as missing URL configuration. |
| 1:44–1:56 | Separate local scratch test: T3 force-push review, physical STOP, unsigned KILL_SWITCH, board lock and unchanged `main` ref. |
| 1:56–2:06 | Explain BIO Core 0 at 20 kHz, the Xous process split, RRAM accounting and the Corigine USB IRQ fix. |
| 2:06–2:12 | Close with the verified results and source repository. |

The STOP test proposed `634f598b096780a1b6a656a216f4f32af0641f47`. Local `main` remained at `a48a246a6a3d215ec3c5ea4be085f280619bff99` and the signed audit head stayed fixed. The host recorded unsigned KILL_SWITCH. [STOP evidence](LAB_LOG.md#december-12-usb-and-stop)

## Optional continuous-camera retake

Keep the OLED and controls visible during review. Record STOP with a second request after verifying the approved push.

### Set up the proof

1. Launch Mission Control in wired USB mode with local Kev and a disposable GitHub repository with Issue #1. OpenCode will read the issue and request a push through the host gateway. [Launch commands](SANDBOX_GATEWAYS.md#prove-one-agent-push)
2. Record the starting GitHub commit in a separate terminal. Verify the board is armed, the dashboard is synced to the intended repository and the signer key matches the independently recorded pin. Set **Smart (Kev)**. [Signer and setup](SANDBOX_GATEWAYS.md#rehearse-locally-with-physical-review)
3. Prepare a second Git intent whose candidate differs from the starting branch for the STOP shot. The separate scratch-remote rehearsal is sufficient if you show its scope on screen. [STOP rehearsal](SANDBOX_GATEWAYS.md#check-physical-stop-over-usb)

### Film it in 2:10

| Time | Show | Say |
| --- | --- | --- |
| 0:00–0:13 | Physical Dabao on the desk alongside the GitHub branch and Mission Control. | “Signet puts a physical approval step between an AI agent and GitHub. Here’s what happens when the agent tries to push.” |
| 0:13–0:36 | Start OpenCode. Show Issue #1, the pending push and Kev’s actual advice. Leave the starting GitHub ref in view. | “OpenCode reads the issue and prepares a commit inside a Linux sandbox. It has no GitHub credentials. Kev checks the risk. GitHub is still on the original commit.” |
| 0:36–1:08 | Turn the physical dial through the repository, branch and commit pages. Hold OK for T2. If Kev raised the tier to T3, enter the displayed code and press OK again. | “The board shows me exactly what will change. The Baochip BIO core reads this dial. The Xous memory management unit separates the signing app from USB parsing. I approve this commit on the board.” |
| 1:08–1:32 | Show the matching commit on GitHub and the verified `ALLOW` receipt. Run the tamper check and show the result. | “Dabao signed the approval. Signet checked the board’s key and released the push. GitHub confirms the same commit, and changing a byte in the audit copy fails verification.” |
| 1:32–2:02 | Take the second pending request, flip physical STOP, and show the lock, blocked result and unchanged branch. Label a scratch-remote shot on screen. | “Here’s a second push. While it’s waiting for approval, I flip STOP. The board locks, the gateway blocks the request, and the branch stays where it was.” |
| 2:02–2:10 | Hold on the physical board and the repository URL. | “The source, wiring and simulator are in the repository.” |

### Keep the evidence

- **OpenCode and Kev.** Save the live pending `git-push` challenge ID, reviewed repo/branch/commit and Kev response. Match that response to the request in the local Kev server log. [Capture command](SANDBOX_GATEWAYS.md#prove-one-agent-push)
- **External effect and receipt.** Keep the starting GitHub SHA, the exact reviewed SHA and the independent post-approval GitHub SHA. Verify that the last two match and the first differs. Keep the signed `ALLOW` for that challenge, the pinned signer and the verified audit head outside the playground. Show the edited copy failing and the original passing. [Audit guarantees](THREAT_MODEL.md#audit-completeness-and-signer-identity)
- **Physical STOP.** Capture the pending candidate, board lock, blocked decision and matching before/after branch SHA. The candidate must differ from the branch. STOP is a rejection observed by the host. A `KILL_SWITCH` observation is unsigned. [STOP limits](THREAT_MODEL.md#threats-and-controls)

### If a service or USB stalls

Keep the physical decision and its effect in one take. If OpenCode is unavailable, caption the fallback **Dashboard-triggered GitHub push**. If GitHub is unavailable, use **Physical Dabao · scratch Git remote**. Label earlier recordings with their date and source and tag software rehearsal footage **Simulator**. [Run evidence](LAB_LOG.md)

## Rehearse a ten-minute judging call

Start with the approval and STOP cuts. Make a fresh request, show the independent GitHub result and verify the signed audit. Walk through how BIO decodes the dial, Xous separates USB from signing, and the on-chip counter tracks eligible payments. Keep the recorded proof ready for a service outage. [BIO waveform](../bio/quad_encoder/quad_encoder.svg) · [RTL reproduction](../bio/quad_encoder/README.md#reproducing-build--rtl-simulation) · [Silicon status](CONTEXT.md#active-stage-gate) · [Threat model](THREAT_MODEL.md) · [CrossBar judging criteria](https://crossbar-inc.com/pages/dabao-hackathon#challenge) · [Organizer form](https://crossbar-inc.com/pages/dabao-submit)
