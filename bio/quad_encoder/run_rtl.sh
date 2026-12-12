#!/usr/bin/env bash
set -euo pipefail

encoder_dir=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
work=$(mktemp -d)
sim=ghcr.io/baochip/bio-sim@sha256:05dc63ee0b8fd1371363474871d46b238c415b60f2efb6b07f1444b6ab35af68

printf 'BIO RTL outputs: %s\n' "$work"
mkdir -p "$work/sw/quad_encoder"
cp "$encoder_dir/quad_encoder.bin" "$work/sw/quad_encoder/"
cp "$encoder_dir/quad_encoder.jsonc" "$work/"
sed -e 's/\[26, 25, 4\]/[26, 25, 1]/' -e 's/quad_encoder\.fst/one_sample.fst/' \
    "$encoder_dir/quad_encoder.jsonc" > "$work/one_sample.jsonc"

for case_name in quad_encoder one_sample; do
    docker run --rm --network none --user "$(id -u):$(id -g)" \
        --volume "$work:/work" "$sim" "$case_name.jsonc" > "$work/$case_name.log"
    fst2vcd -f "$work/waveform/$case_name.fst" -o "$work/$case_name.vcd"
done

python3 "$encoder_dir/render_trace.py" \
    "$work/quad_encoder.vcd" "$work/quad_encoder.log" \
    "$work/one_sample.vcd" "$work/one_sample.log" "$work/quad_encoder.svg"
