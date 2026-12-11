# Bit OLED previews

**COMPILED / SIMULATED.** The twelve PNGs show the 128×64 OLED at 4× scale. The shared renderer draws idle, review, code review, approved, denied, and STOP scenes in SSD1309 page order. Dabao sends successfully displayed framebuffers over USB. Mission Control paints those bytes directly and runs the same renderer in simulation. [Renderer](../../crates/signet-proto/src/oled_scene.rs) · [Wire format](../PROTOCOL.md#oled-and-control-telemetry)

Bit floats every 600 ms and blinks for 100 ms once every 4 seconds while idle. Bit reads the slip during review, stamps it on approval, braces against the gate on denial, and holds a lock on STOP. The progress bar and page count follow the dial. The result gesture plays once, then the approved or blocked screen holds for two seconds. The OLED updates scroll, confirmation code, and STOP on input. [Animation clock](../../crates/signet-proto/src/bit_sprites.rs)

Regenerate and check the PNGs from the repository root.

```sh
CARGO_NET_OFFLINE=true cargo test --locked -p signet-proto --test oled_previews
```

**PENDING ON SILICON.** Compare physical OLED pixels, encoder detents, button lamps, and the budget against the USB mirror. [Bench procedure](../SANDBOX_GATEWAYS.md#mission-control-dashboard)
