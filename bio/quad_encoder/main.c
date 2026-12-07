#include <stdint.h>

#include "bio.h" // MUST be first so _start is placed at 0x0

// Glitch-tolerant 2-pin quadrature rotary-encoder decoder for Baochip-1x BIO.
//
// Designed for the ALPS 360-deg mechanical rotary encoder (4 Gray-code edges
// per tactile detent). Runs on BIO Core 0 at a host-configured sampling quantum
// derived from the 700 MHz fclk.
//
// Host initialization protocol on TX FIFO0 (3 words):
//   word 0: pin_a_shift      (BIO GPIO bit index for Channel A, e.g. 26 -> PC10/BIO26)
//   word 1: pin_b_shift      (BIO GPIO bit index for Channel B, e.g. 25 -> PC9/BIO25)
//   word 2: debounce_samples (consecutive identical quanta required to accept a new state)
//
// Output on RX FIFO0 (32-bit signed two's-complement words):
//   0x00000001 (+1) : 1 full clockwise (CW) detent (4 valid Gray steps)
//   0xFFFFFFFF (-1) : 1 full counter-clockwise (CCW) detent (4 valid Gray steps)
//
// Contact-bounce glitches shorter than `debounce_samples` quanta are rejected
// before entering the quadrature decoder. Illegal 2-bit jumps (00<->11,
// 01<->10) discard any partial detent.

static inline uint32_t sample_ab(uint32_t pin_a_shift, uint32_t pin_b_shift) {
    uint32_t pins = read_gpio_pins();
    uint32_t a = (pins >> pin_a_shift) & 1u;
    uint32_t b = (pins >> pin_b_shift) & 1u;
    return (a << 1) | b;
}

static inline int32_t gray_step(uint32_t prev, uint32_t curr) {
    // 4-bit transition index: (prev << 2) | curr
    // Valid CW (+1):  0->1 (1), 1->3 (7), 3->2 (14), 2->0 (8)
    // Valid CCW (-1): 0->2 (2), 2->3 (11), 3->1 (13), 1->0 (4)
    uint32_t tr = (prev << 2) | curr;
    if (tr == 1u || tr == 7u || tr == 14u || tr == 8u) {
        return 1;
    }
    if (tr == 2u || tr == 11u || tr == 13u || tr == 4u) {
        return -1;
    }
    return 0;
}

void main(void) {
    uint32_t pin_a_shift = pop_fifo0();
    uint32_t pin_b_shift = pop_fifo0();
    uint32_t debounce_samples = pop_fifo0();
    if (pin_a_shift >= 32u || pin_b_shift >= 32u || pin_a_shift == pin_b_shift) {
        while (1) {
            wait_quantum();
        }
    }
    if (debounce_samples == 0u) {
        debounce_samples = 1u;
    }

    uint32_t pin_mask = (1u << pin_a_shift) | (1u << pin_b_shift);
    set_gpio_mask(pin_mask);
    set_input_pins(pin_mask);

    // Require a stable starting state before counting any transitions.
    wait_quantum();
    uint32_t stable = sample_ab(pin_a_shift, pin_b_shift);
    uint32_t streak = 1u;
    while (streak < debounce_samples) {
        wait_quantum();
        uint32_t raw = sample_ab(pin_a_shift, pin_b_shift);
        streak = raw == stable ? streak + 1u : 1u;
        stable = raw;
    }

    uint32_t candidate = stable;
    streak = 0u;
    int32_t accum = 0;

    while (1) {
        wait_quantum();
        uint32_t raw = sample_ab(pin_a_shift, pin_b_shift);

        if (raw == stable) {
            // Back to stable state: cancel any uncommitted bounce candidate.
            streak = 0u;
            continue;
        }
        streak = raw == candidate ? streak + 1u : 1u;
        candidate = raw;
        if (streak < debounce_samples) {
            continue;
        }

        int32_t step = gray_step(stable, candidate);
        stable = candidate;
        streak = 0u;
        if (step == 0) {
            accum = 0;
            continue;
        }

        accum += step;
        if (accum >= 4) {
            push_fifo0(1u); // +1 CW detent
            accum = 0;
        } else if (accum <= -4) {
            push_fifo0(0xFFFFFFFFu); // -1 CCW detent
            accum = 0;
        }
    }
}
