use signet_proto::bit_sprites::BitAnimState::*;
use signet_proto::bit_sprites::{AnimationClock, BitAnimState};
use signet_proto::oled_scene::{pixel, render, Framebuffer, Scene, FB_LEN};
use signet_proto::WireFrame;
use std::{fs, path::Path};

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xedb88320 & (0u32.wrapping_sub(crc & 1)));
        }
    }
    !crc
}

fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &byte in bytes {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    b << 16 | a
}

fn chunk(png: &mut Vec<u8>, kind: &[u8; 4], bytes: &[u8]) {
    png.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    let start = png.len();
    png.extend_from_slice(kind);
    png.extend_from_slice(bytes);
    png.extend_from_slice(&crc32(&png[start..]).to_be_bytes());
}

/// RGB PNG with zlib stored blocks: exact integer 4x scaling, no dependencies.
fn png(fb: &Framebuffer) -> Vec<u8> {
    let mut raw = Vec::with_capacity(256 * (512 * 3 + 1));
    for y in 0..256 {
        raw.push(0); // PNG filter: None
        for x in 0..512 {
            raw.extend_from_slice(if pixel(fb, x / 4, y / 4) {
                &[255, 184, 0]
            } else {
                &[10, 8, 4]
            });
        }
    }
    let mut zlib = vec![0x78, 0x01];
    let count = raw.len().div_ceil(65535);
    for (i, block) in raw.chunks(65535).enumerate() {
        zlib.push(u8::from(i + 1 == count));
        let len = block.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(block);
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&512u32.to_be_bytes());
    ihdr.extend_from_slice(&256u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut png, b"IHDR", &ihdr);
    chunk(&mut png, b"IDAT", &zlib);
    chunk(&mut png, b"IEND", &[]);
    png
}

fn verify_png(bytes: &[u8]) {
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    assert_eq!(&bytes[16..24], &[0, 0, 2, 0, 0, 0, 1, 0]);
    let mut at = 8;
    while at < bytes.len() {
        let len = u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        let end = at + 8 + len;
        assert_eq!(
            crc32(&bytes[at + 4..end]),
            u32::from_be_bytes(bytes[end..end + 4].try_into().unwrap())
        );
        if &bytes[at + 4..at + 8] == b"IDAT" {
            let zlib = &bytes[at + 8..end];
            let mut raw = Vec::new();
            let mut pos = 2;
            loop {
                let final_block = zlib[pos] == 1;
                let n = u16::from_le_bytes(zlib[pos + 1..pos + 3].try_into().unwrap());
                assert_eq!(
                    n,
                    !u16::from_le_bytes(zlib[pos + 3..pos + 5].try_into().unwrap())
                );
                raw.extend_from_slice(&zlib[pos + 5..pos + 5 + n as usize]);
                pos += 5 + n as usize;
                if final_block {
                    break;
                }
            }
            assert_eq!(raw.len(), 256 * (512 * 3 + 1));
            assert_eq!(
                adler32(&raw),
                u32::from_be_bytes(zlib[pos..pos + 4].try_into().unwrap())
            );
        }
        at = end + 4;
    }
    assert_eq!(at, bytes.len());
}

#[test]
fn ui_tick_is_additive_and_omits_absent_fields() {
    let json = r#"{"frame":"ui_tick","v":1,"state":"review","scroll_idx":1,"scroll_total":3,"armed":true,"anim_frame":2}"#;
    let frame: WireFrame = serde_json::from_str(json).unwrap();
    assert_eq!(serde_json::to_string(&frame).unwrap(), json);
    let WireFrame::UiTick(mut tick) = frame else {
        panic!("wrong frame")
    };
    tick.dial_delta = Some(-1);
    tick.dial_position = Some(-15);
    tick.wheel_char = Some("7".into());
    tick.dialed_code = Some("A_".into());
    tick.tier = Some("T3".into());
    tick.spent_micro_usdc = Some(50_000);
    tick.oled_frame = Some("ff".repeat(FB_LEN));
    tick.ok_pressed = Some(true);
    tick.deny_pressed = Some(false);
    let frame = WireFrame::UiTick(tick);
    assert!(serde_json::to_vec(&frame).unwrap().len() < signet_proto::MAX_FRAME_BYTES);
    assert_eq!(
        serde_json::from_slice::<WireFrame>(&serde_json::to_vec(&frame).unwrap()).unwrap(),
        frame
    );
}

#[test]
fn export_exact_hardware_scenes() {
    let output = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/oled_previews");
    fs::create_dir_all(&output).unwrap();
    let examples = [
        ("bit_idle_0", Idle, 0, "", 0),
        ("bit_idle_3_blink", Idle, 7, "", 0),
        ("bit_review_0", Review, 0, "PUSH MAIN", 1),
        ("bit_review_2", Review, 2, "PUSH MAIN", 2),
        ("bit_review_send_sol", Review, 0, "SEND 0.001 SOL", 1),
        ("bit_t3_escalation_0", T3Escalation, 0, "$45.00 USDC", 1),
        ("bit_t3_escalation_1", T3Escalation, 1, "FORCE PUSH", 1),
        ("bit_approved_2", Approved, 2, "", 0),
        ("bit_denied_1", Denied, 1, "", 0),
        ("bit_stopped_0", Stopped, 0, "", 0),
        ("bit_stopped_1", Stopped, 1, "", 0),
    ];
    for (name, state, anim_frame, review_text, scroll_idx) in examples {
        let mut fb = [0; FB_LEN];
        render(
            &mut fb,
            &Scene {
                state,
                anim_frame,
                review_text,
                scroll_idx,
                scroll_total: 3,
                tier: if state == T3Escalation { "T3" } else { "T2" },
                spent_micro_usdc: 50_000,
                ..Scene::default()
            },
        );
        let lit: u32 = fb.iter().map(|b| b.count_ones()).sum();
        assert!((500..3000).contains(&lit), "{name}: {lit}");
        let bytes = png(&fb);
        verify_png(&bytes);
        let path = output.join(format!("{name}.png"));
        fs::write(&path, &bytes).unwrap();
        assert_eq!(fs::read(path).unwrap(), bytes);
    }

    let mut fb = [0; FB_LEN];
    render(
        &mut fb,
        &Scene {
            state: T3Escalation,
            tier: "T3",
            review_text: "FORCE PUSH",
            scroll_idx: 5,
            scroll_total: 5,
            scrolled: true,
            confirm_code: *b"A7",
            dialed: [Some('A'), None],
            wheel_char: '7',
            ..Scene::default()
        },
    );
    let bytes = png(&fb);
    verify_png(&bytes);
    fs::write(output.join("bit_review_code.png"), bytes).unwrap();
}

#[test]
fn progress_follows_real_page_and_stays_still_while_bit_animates() {
    let scene = Scene {
        state: Review,
        tier: "T2",
        review_text: "PUSH MAIN",
        scroll_idx: 1,
        scroll_total: 3,
        ..Scene::default()
    };
    let mut fb = [0; FB_LEN];
    let display = |fb: &Framebuffer| (38..127).map(|x| pixel(fb, x, 49)).collect::<Vec<_>>();
    render(&mut fb, &scene);
    let first = display(&fb);
    render(
        &mut fb,
        &Scene {
            anim_frame: 2,
            ..scene
        },
    );
    assert_eq!(display(&fb), first);
    render(
        &mut fb,
        &Scene {
            scroll_idx: 2,
            ..scene
        },
    );
    let middle = display(&fb);
    render(
        &mut fb,
        &Scene {
            scroll_idx: 3,
            scrolled: true,
            ..scene
        },
    );
    let last = display(&fb);
    // Sample the middle of each of the three segments, before the page label.
    for (bar, expected) in [
        (first, [true, false, false]),
        (middle, [true, true, false]),
        (last, [true; 3]),
    ] {
        assert_eq!([bar[10], bar[32], bar[54]], expected);
    }
}

#[test]
fn every_state_animates_wraps_and_stays_in_its_zone() {
    for state in [Idle, Review, T3Escalation, Approved, Denied, Stopped] {
        assert_eq!(BitAnimState::from_code(state as u8), Some(state));
        assert!(!state.as_str().is_empty());
        for (i, frame) in state.frames().iter().enumerate() {
            assert!(frame.iter().map(|r| r.count_ones()).sum::<u32>() > 40);
            assert_ne!(frame, &state.frames()[(i + 1) % state.frames().len()]);
            assert_eq!(state.frame_at(i as u8), frame);
        }
        assert_eq!(
            state.frame_at(state.frames().len() as u8),
            state.frame_at(0)
        );
        let mut fb = [0; FB_LEN];
        render(
            &mut fb,
            &Scene {
                state,
                ..Scene::default()
            },
        );
        for y in 1..63 {
            assert!((34..38).all(|x| !pixel(&fb, x, y)));
        }
    }
    assert_eq!(BitAnimState::from_code(255), None);
}

#[test]
fn idle_floats_slowly_and_blinks_for_one_hundred_ms_every_four_seconds() {
    let mut clock = AnimationClock::new(Idle, 0);
    assert!(!clock.advance(Idle, 599));
    assert!(clock.advance(Idle, 600));
    assert_eq!(clock.frame(), 1);
    for now in (0..20_000).step_by(5) {
        clock.advance(Idle, now);
        assert_eq!(clock.frame() >= 4, now % 4_000 >= 3_900, "at {now}ms");
        assert_eq!(clock.frame() % 4, ((now / 600) % 4) as u8);
    }
    assert!(clock.advance(Review, 20_001));
    assert_eq!(clock.frame(), 0);
    assert!(!clock.advance(Review, 20_180));
    assert!(clock.advance(Review, 20_181));
    assert_eq!(clock.frame(), 1);
    assert!(clock.advance(Stopped, 20_182));
    assert_eq!(clock.frame(), 0);
    assert!(clock.advance(Approved, 20_183));
    assert_eq!(clock.frame(), 0);
    assert!(clock.advance(Denied, 20_184));
    assert_eq!(clock.frame(), 0);
    assert!(clock.advance(Denied, 20_384));
    assert_eq!(clock.frame(), 2);
    assert!(!clock.advance(Denied, 21_884));
}

#[test]
fn stopped_overrides_review_and_review_preserves_case() {
    let mut stopped = [0; FB_LEN];
    let mut review = [0; FB_LEN];
    render(
        &mut stopped,
        &Scene {
            state: Stopped,
            ..Scene::default()
        },
    );
    render(
        &mut review,
        &Scene {
            state: Review,
            armed: false,
            ..Scene::default()
        },
    );
    assert_eq!(stopped, review);
    render(
        &mut stopped,
        &Scene {
            state: Review,
            review_text: "push Main",
            ..Scene::default()
        },
    );
    render(
        &mut review,
        &Scene {
            state: Review,
            review_text: "PUSH MAIN",
            ..Scene::default()
        },
    );
    assert_ne!(stopped, review);
}
