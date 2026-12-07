# Signet 700 MHz BIO Quadrature Rotary-Encoder Module

The build targets Baochip-1x's PicoRV32 BIO Core 0 with `RV32I + C + Zmmul`, reserves `x16–x31`, and uses `-fno-jump-tables`. The core has no hardware division. The regression runs against the unmodified Baochip-1x ASIC RTL (`bio_bdma_wrapper.sv`) in `_refs/bio-sim`.

## Host Interface (FIFO0)
- **TX FIFO0 (3 init words):** `[pin_a_shift, pin_b_shift, debounce_samples]`
- **RX FIFO0 (streamed detent deltas):**
  - `0x00000001` (`+1`): one full clockwise detent (4 Gray-code transitions)
  - `0xFFFFFFFF` (`-1`): one full counter-clockwise detent (4 Gray-code transitions)

The pin shifts must be distinct and in the range `0–31`. Invalid shifts leave GPIO untouched. The decoder treats `debounce_samples = 0` as `1` and requires that many consecutive matching samples to accept both the startup state and each transition. An accepted two-bit jump clears any partial detent.

At a `10 MHz` sampling quantum with a `700 MHz` fclk, each quantum spans 70 fclk cycles. With `debounce_samples = 4`, allow ~350 or more fclk cycles of stable dwell per phase. RX FIFO0 holds eight words. Drain it before the ninth pending detent, since a write to a full FIFO stalls the BIO core and pauses encoder sampling until space is available.

## Reproducing Build & RTL Simulation
```bash
# 1) Copy module into _refs/bio-sim and compile with Zig 0.15.2 + clang2rustasm.py (erratum-patched)
mkdir -p _refs/bio-sim/sw/quad_encoder
cp -r bio/quad_encoder/. _refs/bio-sim/sw/quad_encoder/
cp bio/quad_encoder/quad_encoder.jsonc _refs/bio-sim/configs/quad_encoder.jsonc
(cd _refs/bio-sim/sw && uv run --with ziglang==0.15.2 python3 -m ziglang build -Dmodule=quad_encoder -Demit-listing=false)

# 2) Run unmodified Baochip-1x ASIC RTL Verilator simulation
(cd _refs/bio-sim && CONTAINER_ENGINE=docker ./container-run configs/quad_encoder.jsonc)
```
