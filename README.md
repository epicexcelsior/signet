# Signet

**Signet** is an open-silicon physical approval key, risk-adaptive design-friction terminal (`T0`–`T3`), and `x402` spend firewall built on the **CrossBar Dabao** (`Baochip-1x` RISC-V SoC + Xous Rust OS + 700 MHz BIO coprocessor). It intercepts high-impact Claude Code `PreToolUse` shell commands and hostile `x402` EIP-3009 USDC payment requests, enforces domain-bound policy and monotonically persistent hardware spend quotas in an MMU-isolated Xous vault, requires tactile physical review (`OK` / `DENY` / rotary code-dial / fail-closed stop-switch), and records every decision in a tamper-evident hash-chained SQLite audit log verifiable by independent tools.

## Architecture

```mermaid
flowchart LR
    subgraph Host["Host Machine (Linux / macOS)"]
        Agent["Claude Code Hook / x402 Client"]
        Proxy["signet-proxy (Rust Host Proxy + Policy + UsbSerialTransport)"]
        AuditDB["SQLite Audit DB (SIGNET_AUDIT_V2 SHA-256 Hash Chain)"]
        Agent --> Proxy
        Proxy --> AuditDB
    end

    subgraph Dabao["CrossBar Dabao (Baochip-1x + Xous MMU)"]
        Comms["signet-comms (USB-CDC NDJSON Parser, No Keystore)"]
        Vault["signet-vault (Policy + k256 EIP-3009/Receipt Signer)"]
        BIO["BIO Core 0 (700 MHz PicoRV32 Quad Encoder)"]
        IO["Physical I/O (SSD1309 SPI2 OLED + OK/DENY + Piezo + PC8 Kill-Switch)"]
        RRAM["Baochip RRAM Key Slot 524 (App Key 140) + OWC Offset 128"]
        Comms -->|"Bounded xous-ipc Page"| Vault
        BIO -->|"RX FIFO0 (+1 / -1)"| Vault
        IO <--> Vault
        Vault <--> RRAM
    end

    subgraph Verifiers["External Independent Verifiers"]
        VerifyCLI["signet-proxy verify-log (Chain + Pubkey Pin + Head/Row Floor)"]
        VerifyPy["scripts/verify_crypto_independent.py (Pure-Python Keccak-256 + secp256k1)"]
    end

    Proxy <-->|"USB-CDC NDJSON (115200 8N1 + 3s Heartbeat)"| Comms
    AuditDB --> VerifyCLI
    AuditDB --> VerifyPy
```

## Reproducible Build & Verification Commands

Run the host, simulator, firmware-build, and RTL checks below from the repository root without touching hardware. Dependencies and reference sources must already be available locally.

Run the combined offline host/simulator checks with `./scripts/check_all.sh` (zero hardware OWC ticks). For a connected Dabao, `signet-proxy doctor --usb /dev/ttyACM0` diagnoses USB readiness, armed state, and the remaining autonomous budget using a heartbeat only. Post-solder hardware diagnostics remain **`PENDING ON SILICON`**.

```bash
# 1. Host workspace unit, protocol golden-vector, sandbox/gateway, cockpit HTTP/SSE, and Linux PTY USB-CDC loopback tests (98 tests)
cargo test --workspace --locked

# 2. Strict lint & formatting gates
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo fmt --all -- --check

# 3. Independent pure-Python cryptographic verification (EIP-712/EIP-3009 + SIGNET_RECEIPT_V1 + 9 negative break-it tests)
python3 -B scripts/verify_crypto_independent.py

# 4. Offline end-to-end Berlin demo harness (MockTuiTransport: Claude PreToolUse block + hostile x402 + audit tamper check)
./scripts/berlin_demo.sh --sim

# 5. Launch Signet Mission Control visual cockpit (offline simulator or live USB Dabao)
cargo build --release -p host-proxy --bin signet-proxy
./target/release/signet-proxy serve --port 8787 --sim
# With physical Dabao connected:
# ./target/release/signet-proxy doctor --usb /dev/ttyACM0
# ./target/release/signet-proxy serve --port 8787 --usb /dev/ttyACM0 --expected-pubkey 02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b

# 6. Reusable Linux kernel sandbox (bubblewrap) & out-of-sandbox gateways
./scripts/signet-run.sh --reset --sim -- echo "isolated inside bwrap"

# 7. CrossBar Dabao Xous UF2 firmware build verification (no USB flash, keeps _refs/xous-core clean)
./scripts/flash_dabao.sh oled-smoke --build-only
./scripts/flash_dabao.sh buttons-piezo-smoke --build-only
./scripts/flash_dabao.sh encoder-switch-smoke --build-only
./scripts/flash_dabao.sh bench-all-smoke --build-only
./scripts/flash_dabao.sh signet --hw-all --build-only

# 8. Standalone ESP32-C6 bare-metal Rust BLE GATT bridge (excluded from root workspace)
rustc --test esp32c6-bridge/src/framing.rs -o /tmp/test_c6_framing && /tmp/test_c6_framing && rm -f /tmp/test_c6_framing
(cd esp32c6-bridge && cargo build --release --locked)

# 9. BIO Core 0 quadrature encoder build & unmodified Baochip-1x ASIC RTL Verilator simulation
mkdir -p _refs/bio-sim/sw/quad_encoder
cp -r bio/quad_encoder/. _refs/bio-sim/sw/quad_encoder/
cp bio/quad_encoder/quad_encoder.jsonc _refs/bio-sim/configs/quad_encoder.jsonc
(cd _refs/bio-sim/sw && uv run --with ziglang==0.15.2 python3 -m ziglang build -Dmodule=quad_encoder -Demit-listing=false)
(cd _refs/bio-sim && CONTAINER_ENGINE=docker ./container-run configs/quad_encoder.jsonc)
```

> **OWC Hardware Budget:** As of the 2026-12-09 silicon gate, Dabao `HMV91R` has **`95/100` autonomous ticks remaining** on hardware OWC slot `128` (`5` consumed; `$0.95` / `19` more `$0.05` T0 runs). Each live `$0.05` approval permanently consumes `5` ticks. Use `./scripts/berlin_demo.sh --sim` for rehearsals. At the `100`-tick autonomous ceiling, rotate to the next unused application OWC slot (`129..=255`) and increment `policy_epoch` together; see [OWC budget and rotation rules](docs/CONTEXT.md#hardware-owc-demo-budget--rehearsal-rules).

## Verified Proof Matrix

**Sprint 1 Silicon Gate PASSED on 2026-12-09:** `bench-all-smoke` Steps 3+4 and `signet --hw-all` Step 5 over USB-C. The matrix separates observed silicon evidence from compiled/simulated checks and remaining physical work.

| Verification Item | Status | Evidence & Scope |
|---|---|---|
| Bare Dabao (`SN: HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) USB-C boot & console | **`LIVE ON SILICON`** | Step 1 PASS (`1d50:6196` `boot1` + `1d50:6197` Xous console over `/dev/ttyACM0`). [Lab Log](docs/LAB_LOG.md) |
| 2.42" `JOY-IT COM-OLED2.42` (SSD1309, 4-wire SPI2 `PC0`–`PC3` + `PC12` RST) | **`LIVE ON SILICON`** | Step 2 PASS on isolated rig (2026-12-07) and full 830-pt breadboard (2026-12-08) with animated splash + `/dev/ttyACM0` telemetry. [Lab Log](docs/LAB_LOG.md) |
| Protocol, Host Proxy, Gateways, Cockpit & PTY Suite | **`COMPILED / SIMULATED`** | `CARGO_NET_OFFLINE=true cargo test --workspace --locked` **98/98 PASS** (`12` `signet-proto` golden vectors + `5` host unit + `29` end-to-end incl. `13` PTY loopback + `19` sandbox/gateway + `12` audit-fix + `21` Mission Control HTTP/SSE/JS tests); `clippy -D warnings`, `cargo fmt --check`, and `./scripts/check_all.sh` PASS. |
| Reusable `bwrap` Sandbox, `git-gate`, `solana-gate`, `mcp-proxy` & Mission Control (`serve --sim`) | **`COMPILED / SIMULATED`** | Real Linux `bubblewrap` kernel isolation (`--unshare-net`, read-only OS, masked `.env`, hidden host credentials), receipt-gated Git snapshots & offline Ed25519 Solana Legacy tx signing, bidirectional stdio MCP firewall, and std-only localhost HTTP/SSE cockpit (`signet-proxy serve --sim`). Cockpit `--usb` live Dabao session remains **`PENDING ON SILICON`**. [Sandbox & Cockpit Runbook](docs/SANDBOX_GATEWAYS.md) |
| Independent Pure-Python Cryptographic Verifier | **`COMPILED / SIMULATED`** | `python3 -B scripts/verify_crypto_independent.py` PASS: exact `EIP-712` / `EIP-3009` + `SIGNET_RECEIPT_V1` + `SIGNET_AUDIT_V2` match against live Rust `k256` output + **9/9 negative tamper/malleability/v-flip rejections**. [Crypto Proof](docs/crypto_verify_proof.txt) |
| Offline Berlin Demo Harness (`--sim`) | **`COMPILED / SIMULATED`** | `./scripts/berlin_demo.sh --sim` PASS: blocks `git push --force origin main` (`T3 DENY`, bare remote SHA untouched), executes `/api/quote` (`HTTP 200`, `T0 ALLOW`) & `/api/trap` (`HTTP 402`, `T3 DENY`), verifies 3-row hash chain, and rejects 1-byte SQLite tamper (`exit=1`). |
| BIO Core 0 Quadrature Encoder RTL Simulation | **`COMPILED / SIMULATED`** | Unmodified Baochip-1x `bio_bdma_wrapper.sv` Verilator sim (700 MHz fclk, 10 MHz quantum, 69 words, 34,000 cycles, adversarial 2-bit jumps) drained RX FIFO0 `[+1, +1, -1]`. [BIO Sim Proof](docs/bio_sim_proof.txt) |
| Detached Xous Dabao Firmware Images (`apps.uf2`) | **`COMPILED / SIMULATED`** | All 5 UF2 targets (`oled-smoke`, `buttons-piezo-smoke`, `encoder-switch-smoke`, `bench-all-smoke`, `signet --hw-all`) compile with `0` Signet warnings via `./scripts/flash_dabao.sh <target> --build-only` (`wait_for_hal()` race fix + OWC wear-limit guard included). |
| Unified Breadboard Controls (`bench-all-smoke`: Steps 3+4) | **`LIVE ON SILICON`** | PASS (2026-12-09), unified 830-pt breadboard: `BTN_OK` (`PC7`) tap/hold, `BTN_DENY` (`PB1`), `PIEZO` (`PB2`) confirm/danger chimes, `ENC_A`/`ENC_B` (`PC10`/`PC9` on BIO Core 0) CW/CCW detents, and fail-closed `KILL_SWITCH`/`ARMED` (`PC8`). [Lab Log](docs/LAB_LOG.md) |
| End-to-End USB-C Hardware Approval (`signet --hw-all`: Step 5) | **`LIVE ON SILICON`** | PASS (2026-12-09), `signet-proxy ping --usb /dev/ttyACM0` + `./scripts/berlin_demo.sh --usb /dev/ttyACM0`: Row 1 `tool_call` (`git push --force origin main`) OLED + `PB1` `T3 DENY`, bare remote SHA unchanged; Row 2 `/api/quote` `$0.05` USDC `T0 ALLOW`, 65-byte EIP-3009 secp256k1 signature, hardware OWC slot `128` `0 → 5` ticks; Row 3 `/api/trap` `$45.00` USDC `T3 DENY`. `verify-log` verified all 3 signed rows and rejected a 1-byte tampered copy. [Lab Log](docs/LAB_LOG.md) |
| Standalone ESP32-C6 Bare-Metal Rust BLE GATT Bridge (`esp32c6-bridge/`, zero keys, loopback stub) | **`LIVE ON SILICON`** | PASS (2026-12-10) on physical `esp32c6 (rev v0.2, 4MB)` over `/dev/ttyACM0` (`303a:1001`, BLE `D0:BD:A3:AC:96:A0`, `SIGNET-BLE`, `mtu=251`): flashed via `espflash`, zero-panic boot, live Linux `bleak` GATT scan/discovery, banner check, pre-CCCD write, 248 B max-MTU write, 4,096 B boundary, 4,097 B & 5,011 B overflow rejection + recovery, TX clear on disconnect, and 3 consecutive reconnect cycles. Dabao `PC11`/`PB3` physical UART wiring remains **`PENDING ON SILICON`** post-Berlin. [ESP32-C6 BLE Proof](docs/esp32c6_ble_proof.txt), [Bridge README](esp32c6-bridge/README.md) |
| Perfboard transfer, Dabao USB cockpit check & post-solder USB diagnostics | **`PENDING ON SILICON`** | Transfer the verified circuit and recheck `ping --usb /dev/ttyACM0`, `doctor --usb /dev/ttyACM0`, and `serve --usb /dev/ttyACM0`; see [Perfboard Guide](docs/PERFBOARD_GUIDE.md). |
| Integrated mid-prompt `KILL_SWITCH` override & Dabao↔ESP32-C6 UART wiring | **`PENDING ON SILICON`** | Physically open `PC8` during a pending `signet --hw-all` challenge and (post-Berlin Sprint 2) wire ESP32-C6 UART to Dabao `PC11`/`PB3` (3.3V only). |

The Step 5 hardware-provisioned compressed secp256k1 public key is `02a96c9621e9b07e640141563e477997edb8d25f6f65a4e968c92b2fb5fcf94a3b` (RRAM application key `140`, absolute slot `524`). Upstream keystore per-PID/per-slot ACLs remain a Sprint 1b/2 hardening item. Remaining Sprint 2 scope (`Dabao↔ESP32-C6 UART integration`, `Seeker phone`, `Solana badge`, `OpenSK FIDO2`, `CAD/enclosure`, `Path B GPIO-HIL`) remains parked post-Berlin.

## Documentation & Proof Artifacts

- [Project Context & Active Stage Gate](docs/CONTEXT.md)
- [Wire Protocol & Policy Specification (v1)](docs/PROTOCOL.md)
- [Threat Model & Audit Guarantees](docs/THREAT_MODEL.md)
- [Keystore Caller-Gate & Per-Slot ACL Plan (Sprint 1b/2)](docs/KEYSTORE_ACL_PLAN.md)
- [Architecture Decision Records (ADR-001 to ADR-006)](docs/ADR.md)
- [Hardware Pinout, Safety Rules & Bring-Up Sequence](docs/HARDWARE_PINOUT.md)
- [Perfboard Transfer & Post-Solder Checks](docs/PERFBOARD_GUIDE.md)
- [Resilience & Long-Term Hardening Backlog](docs/RESILIENCE_TODO.md)
- [Sandbox, Gateways & Mission Control Runbook](docs/SANDBOX_GATEWAYS.md)
- [ESP32-C6 Bare-Metal Rust BLE Bridge README](esp32c6-bridge/README.md)
- [ESP32-C6 Live BLE Silicon Proof](docs/esp32c6_ble_proof.txt)
- [BIO Verilator RTL Simulation Proof](docs/bio_sim_proof.txt)
- [Independent Pure-Python Crypto Verification Proof](docs/crypto_verify_proof.txt)
- [Lab Log (Live Silicon vs. Compiled/Simulated Ledger)](docs/LAB_LOG.md)
- [Overnight Berlin Cockpit & ESP32-C6 Report](docs/OVERNIGHT_BERLIN_REPORT.md)
- [Overnight Sprint 1 Hardening Report (Historical)](docs/OVERNIGHT_REPORT.md)
