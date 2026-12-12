# Signet’s BIO dial decoder

**COMPILED / SIMULATED.** Baochip-1x BIO Core 0 ran the same [274-byte firmware](quad_encoder.bin) that Signet’s [Dabao app embeds](../../dabao-app/encoder-switch-smoke/src/controls.rs). The core accepted two clockwise detents and one counterclockwise detent. It sent `+1, +1, −1` to the host over FIFO0. The host reads those signed deltas to scroll the review.

[![RTL waveforms for the encoder inputs and FIFO0 writes, with a zoom comparing four-sample and one-sample debounce](quad_encoder.svg)](quad_encoder.svg)

The [test stimulus](quad_encoder.jsonc) injects a 70-cycle pulse that briefly completes a clockwise sequence. With four consecutive matching samples required, BIO waits for the final edge to settle before writing `+1`. With one sample required, it writes `+1` early. Both runs finish with the same three words, so the regression checks **when Core 0 writes each word** as well as what the host drains. The noise burst and both illegal two-bit jumps produce zero writes.

The regression uses a 700 MHz fabric clock and a 10 MHz sampling quantum. The Dabao app configures 20 kHz and 16 consecutive samples. The [December 9 bench run](../../docs/HARDWARE_PINOUT.md#hardware-bring-up-sequence-steps-15) separately verified clockwise and counterclockwise detents **LIVE ON SILICON**.

## FIFO0 interface

| Direction | Words |
| --- | --- |
| Host → BIO | `[pin_a_shift, pin_b_shift, debounce_samples]` |
| BIO → host | `0x00000001` (clockwise) or `0xffffffff` (counterclockwise) per full detent |

The pin shifts must be distinct and in `0–31`. Invalid shifts leave GPIO untouched. A debounce threshold of zero defaults to one. The decoder waits for that many consecutive matching samples at startup and on each transition. Valid Gray-code steps accumulate by direction. An accepted two-bit jump clears any partial detent. FIFO0 holds eight words. When full, a BIO write stalls sampling until the host frees a slot.

<a id="reproducing-build--rtl-simulation"></a>
## Reproducing build and RTL simulation

Run from the Signet root on Linux x86-64 with Docker, Python 3.9 or later and `fst2vcd` from GTKWave.

```bash
./bio/quad_encoder/run_rtl.sh
```

The script stages the checked-in binary and config in a temporary directory, runs both cases against Baochip’s [bio-sim 0.2.0 image](https://github.com/baochip/bio-sim/tree/8f910ae5d2d3b17d24bc22f9ec70c1d6eb56741b) pinned by digest, and converts the recorded FST files to VCD. It checks the FIFO writes, host drain and Core 0 trap flag before generating the SVG. Success prints `PASS: FIFO0 [1, 1, -1], no Core 0 trap, premature write only in the one-sample run` and the SVG path. Use `cmp` against [the checked-in SVG](quad_encoder.svg) to verify byte-for-byte reproduction.

The FST files are under `waveform/` in the printed output directory. Open `quad_encoder.fst` in [BIO-surfer](https://baochip.com/bio-surfer/) to inspect the full trace. The [renderer](render_trace.py) names the RTL signals it reads. It timestamps each accepted push at the FIFO0 level increment following Core 0’s FIFO0 write request. Trace timestamps include simulator setup and bus transactions.

### Rebuild the BIO firmware

Run from the Signet root with Git and `uv`. The C toolchain comes from a separately pinned [bio-sim source revision](https://github.com/baochip/bio-sim/tree/7e9c9615e1c900c7ddae1c4645a87078b217abc3) with the BIO erratum and post-link checks.

```bash
source_checkout=$(mktemp -d)
git -C "$source_checkout" init -q
git -C "$source_checkout" fetch --depth=1 https://github.com/baochip/bio-sim.git 7e9c9615e1c900c7ddae1c4645a87078b217abc3
git -C "$source_checkout" checkout --detach FETCH_HEAD
mkdir -p "$source_checkout/sw/quad_encoder"
cp bio/quad_encoder/main.c "$source_checkout/sw/quad_encoder/"
(
  cd "$source_checkout/sw"
  uv run --with ziglang==0.15.2 python3 -m ziglang build -Dmodule=quad_encoder -Demit-listing=false
)
cmp "$source_checkout/sw/quad_encoder/quad_encoder.bin" bio/quad_encoder/quad_encoder.bin
```

The build targets BIO’s PicoRV32 with `RV32I + C + Zmmul`, reserves `x16–x31`, and disables jump tables. The core has no hardware division. A successful `cmp` exits zero.
