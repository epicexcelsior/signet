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

All commands below run completely offline from the repository root (zero hardware required for host/simulator/RTL checks):

```bash
# 1. Host workspace unit, protocol golden-vector, and Linux PTY USB-CDC loopback tests (38 tests)
cargo test --workspace

# 2. Strict lint & formatting gates
cargo clippy --workspace --all-targets -- -D warnings
cargo fmt --all -- --check

# 3. Independent pure-Python cryptographic verification (EIP-712/EIP-3009 + SIGNET_RECEIPT_V1 + 9 negative break-it tests)
python3 -B scripts/verify_crypto_independent.py

# 4. Offline end-to-end Berlin demo harness (MockTuiTransport: Claude PreToolUse block + hostile x402 + audit tamper check)
./scripts/berlin_demo.sh --sim

# 5. CrossBar Dabao Xous UF2 firmware build verification (no USB flash, keeps _refs/xous-core clean)
./scripts/flash_dabao.sh oled-smoke --build-only
./scripts/flash_dabao.sh buttons-piezo-smoke --build-only
./scripts/flash_dabao.sh encoder-switch-smoke --build-only
./scripts/flash_dabao.sh bench-all-smoke --build-only
./scripts/flash_dabao.sh signet --hw-all --build-only

# 6. BIO Core 0 quadrature encoder build & unmodified Baochip-1x ASIC RTL Verilator simulation
mkdir -p _refs/bio-sim/sw/quad_encoder
cp -r bio/quad_encoder/. _refs/bio-sim/sw/quad_encoder/
cp bio/quad_encoder/quad_encoder.jsonc _refs/bio-sim/configs/quad_encoder.jsonc
(cd _refs/bio-sim/sw && uv run --with ziglang==0.15.2 python3 -m ziglang build -Dmodule=quad_encoder -Demit-listing=false)
(cd _refs/bio-sim && CONTAINER_ENGINE=docker ./container-run configs/quad_encoder.jsonc)
```

> **OWC Hardware Budget Warning:** Never loop live `T0` payments against physical Dabao silicon during rehearsal. Each live `$0.05` `T0` approval permanently burns `5` of the `100` autonomous OWC ticks (`20` runs max before `T3` escalation). Always use `./scripts/berlin_demo.sh --sim` for rehearsals and reserve `./scripts/berlin_demo.sh --usb /dev/ttyACM0` for silicon gate checks and live demos.

## Verified Proof Matrix

Signet strictly separates live silicon evidence from compiled/simulated verification and pending hardware gates:

| Verification Item | Status | Evidence & Scope |
|---|---|---|
| Bare Dabao (`SN: HMV91R`, Stepping `A0`, `boot1 v0.10.0-61-g5397e1b48`) USB-C boot & console | **`LIVE ON SILICON`** | Step 1 PASS (`1d50:6196` `boot1` + `1d50:6197` Xous console over `/dev/ttyACM0`). [Lab Log](docs/LAB_LOG.md) |
| 2.42" `JOY-IT COM-OLED2.42` (SSD1309, 4-wire SPI2 `PC0`–`PC3` + `PC12` RST) | **`LIVE ON SILICON`** | Step 2 PASS on isolated rig (2026-12-07) and full 830-pt breadboard (2026-12-08) with animated splash + `/dev/ttyACM0` telemetry. [Lab Log](docs/LAB_LOG.md) |
| Protocol, Host Proxy & Linux PTY USB-CDC Loopback Suite | **`COMPILED / SIMULATED`** | `cargo test --workspace` **38/38 PASS** (`12` `signet-proto` golden vectors + `1` host unit + `25` host integration incl. `9` PTY loopback tests); `clippy -D warnings` & `cargo fmt --check` PASS. |
| Independent Pure-Python Cryptographic Verifier | **`COMPILED / SIMULATED`** | `python3 -B scripts/verify_crypto_independent.py` PASS: exact `EIP-712` / `EIP-3009` + `SIGNET_RECEIPT_V1` + `SIGNET_AUDIT_V2` match against live Rust `k256` output + **9/9 negative tamper/malleability/v-flip rejections**. [Crypto Proof](docs/crypto_verify_proof.txt) |
| Offline Berlin Demo Harness (`--sim`) | **`COMPILED / SIMULATED`** | `./scripts/berlin_demo.sh --sim` PASS: blocks `git push --force origin main` (`T3 DENY`, bare remote SHA untouched), executes `/api/quote` (`HTTP 200`, `T0 ALLOW`) & `/api/trap` (`HTTP 402`, `T3 DENY`), verifies 3-row hash chain, and rejects 1-byte SQLite tamper (`exit=1`). |
| BIO Core 0 Quadrature Encoder RTL Simulation | **`COMPILED / SIMULATED`** | Unmodified Baochip-1x `bio_bdma_wrapper.sv` Verilator sim (700 MHz fclk, 10 MHz quantum, 69 words, 34,000 cycles, adversarial 2-bit jumps) drained RX FIFO0 `[+1, +1, -1]`. [BIO Sim Proof](docs/bio_sim_proof.txt) |
| Detached Xous Dabao Firmware Images (`apps.uf2`) | **`COMPILED / SIMULATED`** | All 5 UF2 targets (`oled-smoke`, `buttons-piezo-smoke`, `encoder-switch-smoke`, `bench-all-smoke`, `signet --hw-all`) compile with `0` Signet warnings via `./scripts/flash_dabao.sh <target> --build-only` (`wait_for_hal()` race fix + OWC wear-limit guard included). |
| Unified Breadboard Controls (`bench-all-smoke`: Steps 3+4) | **`PENDING ON SILICON`** | `BTN_OK` (`PC7`), `BTN_DENY` (`PB1`), `PIEZO` (`PB2`), `ENC_A`/`ENC_B` (`PC10`/`PC9` on BIO Core 0), and fail-closed `KILL_SWITCH` (`PC8`) wired on 830-pt breadboard; awaiting live flash & 5-check run. |
| End-to-End USB-C Hardware Approval (`signet --hw-all`: Step 5) | **`PENDING ON SILICON`** | Live `signet-proxy ping --usb /dev/ttyACM0`, `./scripts/berlin_demo.sh --usb /dev/ttyACM0`, physical `PC8` `KILL_SWITCH` override, and silicon-signed `verify-log` tamper check. |

## Documentation & Proof Artifacts

- [Project Context & Active Stage Gate](docs/CONTEXT.md)
- [Wire Protocol & Policy Specification (v1)](docs/PROTOCOL.md)
- [Threat Model & Audit Guarantees](docs/THREAT_MODEL.md)
- [Keystore Caller-Gate & Per-Slot ACL Plan (Sprint 1b/2)](docs/KEYSTORE_ACL_PLAN.md)
- [Architecture Decision Records (ADR-001 to ADR-006)](docs/ADR.md)
- [Hardware Pinout, Safety Rules & Bring-Up Sequence](docs/HARDWARE_PINOUT.md)
- [BIO Verilator RTL Simulation Proof](docs/bio_sim_proof.txt)
- [Independent Pure-Python Crypto Verification Proof](docs/crypto_verify_proof.txt)
- [Lab Log (Live Silicon vs. Compiled/Simulated Ledger)](docs/LAB_LOG.md)
- [Overnight Sprint 1 Hardening Report & Morning Checklist](docs/OVERNIGHT_REPORT.md)
