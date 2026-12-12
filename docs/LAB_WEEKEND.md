# Signet • December 12–14 bench card

**Aim for a working, serviceable USB unit with a visible veto.** Keep the [recorded approval](DEMO.md) and working breadboard as fallbacks. An open carrier that passes STOP is enough for filming. Use the [submission schedule](ROADMAP.md#now--crossbar-hackathon) to keep December 15 free for review.

## Saturday · Preserve the working demo

- [ ] Pack the [tools and sockets](PERFBOARD_GUIDE.md#1-lay-out-the-component-side-before-soldering), actual caps, nuts, washers, spare switches, standoffs, M3 fasteners, two data cables, laptop and phone stand. Check printer access and bring the [CAD sources](../cad/README.md).
- [ ] Shoot ten seconds of the intact breadboard, screen and hands. Capture both wiring ends. Save the armed USB baseline and a [local STOP result](SANDBOX_GATEWAYS.md#check-physical-stop-over-usb). Keep the original wiring available for rollback.
- [ ] The [keystore test](../scripts/patches/README.md) remains the next security proof. On the original setup, identify the image pair and confirm a distinct test caller is available before scheduling a separately authorized flash. Record denial and unchanged state. If unavailable, keep the claim pending and preserve the working image through transfer.

## Sunday · Measure before committing the layout

1. **First print.** Measure the loose parts. Compare with the [control coupon](../cad/README.md#first-print--test-loose-controls-at-lid-thickness) and regenerate if needed. Slice at 100%. While it prints, mark both board faces and meter loose contacts.
2. **Dry fit.** Try the coupon, then the wafer with the actual USB plug. Hold the full stack at lid height. If buttons cannot reach or glass touches, stop the shell print. Resolve cap height and mounting before fixing control positions.
3. **Build.** Disconnect USB and remove modules. Follow the [mirrored solder guide and five meter checks](PERFBOARD_GUIDE.md). Keep the four radio pads empty. Photograph both faces before inserting anything. Never use a generated image to identify a pin.
4. **Prove.** First boot with STOP open must show stopped. Arm and repeat the baseline. Test signed DENY and mid-review STOP against scratch Git. STOP must leave the ref unchanged without a signed row. Check recovery after rearming. Repeat after fastening. If uncertain, power down and return to the original wiring.

| Record in mm | Actual |
|---|---|
| Encoder thread / STOP thread / cap W × L | ____ / ____ / ____ × ____ |
| Board W × L / mounting centres | ____ × ____ / ____ |
| OLED centre X, Y / height above carrier | ____, ____ / ____ |
| Socket stack / board-to-panel gap / cap reach | ____ / ____ / ____ |
| USB plug clearance / nut clearance / free button travel | ____ / ____ / ____ |

## Monday · Show the decision

- [ ] Film the hand, dial and OLED together. Show a request waiting, the physical veto and unchanged local branch. Pair it with the existing verified GitHub approval. Label the two runs separately. [Shot plan and receipt verification](DEMO.md)
- [ ] Save the revision, image IDs if known, meter results, before/after refs, signed DENY, unsigned STOP, commands and exit codes in the [lab log](LAB_LOG.md). Review the cut for secrets and legibility on a phone. Keep publishing a separate decision.

**Parallel work while prints run.** With the iron parked, run the [standalone C6 check](../esp32c6-bridge/README.md#lab-check-without-soldering) on its own USB cable. Save the result and board photos. A passing radio still needs a simulated and tested Dabao BIO serial link. Compare the [three marks](brand/README.md) on paper while the case is editable. Neither task blocks filming.
