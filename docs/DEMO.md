# CrossBar demo · Recorded physical approval

**The December 12 run succeeded on the real board.** Sandboxed OpenCode read the issue and requested a Git push; local Kev advised allow (41.92% choice probability, risk 55/100); physical T2 review produced a pinned signed ALLOW; GitHub independently matched [`5bc8aebf7274a38911f44124d1f818fb3616d2ae`](https://github.com/epicexcelsior/signet-demo/commit/5bc8aebf7274a38911f44124d1f818fb3616d2ae). Only `SIGNET_OPENCODE_DEMO.md` changed. [Signed receipt](evidence/opencode_github_receipt.json) · [Current evidence](CONTEXT.md#active-stage-gate)

## Produced 2:12 cut

The local `Signet.mp4` is a silent, captioned cut of that real continuous approval run plus a separately recorded physical STOP test against a fresh local scratch force push. Its OLED display is a pixel-exact decode of captured 128 × 64 hardware framebuffer bytes in SSD1309 page order. Captured physical dial and OK states remain in sequence at 1× speed. The STOP excerpt also plays at 1×, then holds its final captured frame while the unchanged branch is shown. The cut is labeled **recorded telemetry playback**; its hardware photograph is a reference image. It uses no simulated interactions or fabricated physical footage.

| Time | Recorded story |
| --- | --- |
| 0:00–0:22 | The agent proposes an action; the trusted gateway waits for physical authorization. |
| 0:22–0:30 | Introduce the recorded run and its evidence. |
| 0:30–1:31.5 | Replay the captured OLED and input telemetry: idle, Kev assessment, T2 review, dial to the final page, held OK, signed ALLOW and approved state. |
| 1:31.5–1:44 | Show the exact independently verified GitHub commit and retained receipt. The follow-up webhook block is identified as missing URL configuration. |
| 1:44–1:56 | Separate local scratch test: T3 force-push review, physical STOP, unsigned KILL_SWITCH, board lock and unchanged `main` ref. |
| 1:56–2:06 | Explain BIO Core 0 at 20 kHz, the Xous process split, RRAM accounting and the Corigine USB IRQ fix. |
| 2:06–2:12 | Close with the verified results and source repository. |

Verify the public approval offline with Python 3 plus `pycryptodomex` and `ecdsa`:

```bash
python3 -B scripts/verify_crypto_independent.py --opencode-receipt
```

The verifier authenticates the exact Git action and pinned receipt, and rejects a changed commit. Physical review, Kev and provider delivery are separate observations from the captured run and independent GitHub check. The follow-up webhook was blocked by missing configuration. The physical STOP proof comes from the separate local test, not a GitHub denial. Its candidate was `634f598b096780a1b6a656a216f4f32af0641f47`; local `main` stayed at `a48a246a6a3d215ec3c5ea4be085f280619bff99` before and after STOP. The captured KILL_SWITCH is unsigned and does not add a signed denial receipt.

## Optional continuous-camera retake

The following 2:10 script is an alternative filming plan. It is not a description of shots already present in the produced cut. Keep the physical OLED and controls visible when someone acts. Add a separate STOP request only after the successful approval proof.

### Set up the proof

1. Have GitHub’s `main` branch on a disposable repository, Mission Control in wired USB mode, the local Kev server and the OLED camera ready. Use a disposable repository with Issue #1. OpenCode reads the issue, writes a small update and requests a push through the host gateway. [Launch commands](SANDBOX_GATEWAYS.md#prove-one-agent-push)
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

Use a continuous take for the active physical decision and its effect. Trim long OpenCode waits if needed while keeping the same challenge and commit visible. If OpenCode is unavailable, the dashboard-triggered Kev → Dabao → GitHub push can show the same physical authorization boundary. Caption it **Dashboard-triggered GitHub push** and adjust the narration. If GitHub is unavailable, show **Physical Dabao · scratch Git remote**. Label earlier recordings with their date and source. Mark software rehearsal footage **Simulator**. Use the [lab log](LAB_LOG.md) to check which claims each run supports.

## Rehearse a ten-minute judging call

Reserve the first two minutes for the approval and STOP story. Then make a fresh request while the judges watch, show its independent GitHub verification and open the audit. Use the remaining time to walk through one layer at a time: the sandbox's private gateway, the BIO encoder source and waveform, the Xous process split, and the current proof of the keystore and counter. Keep the [silicon status](CONTEXT.md#active-stage-gate) and [threat model](THREAT_MODEL.md) open for questions. Have the recorded demo ready if the live environment stalls. [Organizer form](https://crossbar-inc.com/pages/dabao-submit)
