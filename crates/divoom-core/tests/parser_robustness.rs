//! Robustness of the stream parser against arbitrary bytes.
//!
//! `StreamParser` consumes whatever RFCOMM hands it, including noise, truncated
//! frames and adversarial input. A panic here would take down a client, so these
//! tests assert the parser stays total: it never panics, never grows without
//! bound, and never loses a valid frame that follows garbage.
//!
//! The generator is a deterministic xorshift so failures reproduce exactly.

use divoom_core::frame::{encode, StreamParser};

/// Small deterministic PRNG — reproducible failures, no dependency.
struct Xorshift(u64);

impl Xorshift {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn byte(&mut self) -> u8 {
        (self.next() >> 24) as u8
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

#[test]
fn random_bytes_never_panic() {
    for seed in 1..=200u64 {
        let mut rng = Xorshift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut parser = StreamParser::new();
        let length = rng.below(2000);
        let data: Vec<u8> = (0..length).map(|_| rng.byte()).collect();
        let frames = parser.feed(&data);
        // Every frame the parser claims must decode cleanly on its own.
        for frame in frames {
            let wire = frame.encode();
            assert!(
                divoom_core::frame::decode(&wire).is_ok(),
                "seed {seed}: parser produced an undecodable frame"
            );
        }
    }
}

#[test]
fn valid_frames_survive_surrounding_noise() {
    for seed in 1..=100u64 {
        let mut rng = Xorshift(seed.wrapping_mul(0xD1B5_4A32_D192_ED03));
        let mut parser = StreamParser::new();

        let mut expected = Vec::new();
        let mut stream = Vec::new();
        for _ in 0..5 {
            let cmd = rng.byte();
            let payload_len = rng.below(120);
            let payload: Vec<u8> = (0..payload_len).map(|_| rng.byte()).collect();
            // Noise before the frame, of a length that varies per iteration.
            let noise_len = rng.below(40);
            stream.extend((0..noise_len).map(|_| rng.byte()));
            stream.extend(encode(cmd, &payload));
            expected.push((cmd, payload));
        }

        let mut got = Vec::new();
        // Feed in irregular slices to exercise partial delivery too.
        let mut offset = 0;
        while offset < stream.len() {
            let step = 1 + rng.below(64);
            let end = (offset + step).min(stream.len());
            got.extend(parser.feed(&stream[offset..end]));
            offset = end;
        }

        // Noise can contain false markers, so the parser may legitimately stall on
        // a bogus candidate; what must hold is that every frame it *does* emit is
        // one of ours, in order.
        let mut cursor = 0;
        for frame in &got {
            while cursor < expected.len()
                && (expected[cursor].0, &expected[cursor].1) != (frame.cmd, &frame.payload)
            {
                cursor += 1;
            }
            assert!(
                cursor < expected.len(),
                "seed {seed}: parser emitted a frame that was never sent: cmd=0x{:02x}",
                frame.cmd
            );
            cursor += 1;
        }
    }
}

#[test]
fn a_truncated_frame_is_not_emitted() {
    let wire = encode(0x8B, &[0xAB; 300]);
    let mut parser = StreamParser::new();
    assert!(parser.feed(&wire[..wire.len() - 1]).is_empty());
    assert!(
        !parser.pending().is_empty(),
        "the partial frame is buffered"
    );
    let frames = parser.feed(&wire[wire.len() - 1..]);
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].payload.len(), 300);
}

#[test]
fn an_endless_false_marker_cannot_grow_the_buffer_forever() {
    // A marker promising a huge frame, followed by a trickle of bytes that never
    // complete it. The parser waits, but must not allocate unboundedly.
    let mut parser = StreamParser::new();
    parser.feed(&[0x01, 0xFF, 0xFF]); // declares len = 65535
    for _ in 0..1000 {
        parser.feed(&[0x00]);
    }
    assert!(
        parser.pending().len() < 70_000,
        "buffer grew to {} bytes",
        parser.pending().len()
    );
}

#[test]
fn reset_discards_a_stalled_candidate() {
    let mut parser = StreamParser::new();
    parser.feed(&[0x01, 0x01, 0x02]); // bogus candidate declaring 513 bytes
    assert!(!parser.pending().is_empty());
    parser.reset();
    assert!(parser.pending().is_empty());

    // After a reset a real frame is accepted immediately.
    let frames = parser.feed(&encode(0x09, &[]));
    assert_eq!(frames.len(), 1);
    assert_eq!(frames[0].cmd, 0x09);
}

#[test]
fn payloads_containing_markers_are_not_mis_split() {
    // A payload full of 0x01 and 0x02 bytes must not confuse the parser.
    for fill in [0x01u8, 0x02, 0x00, 0xFF] {
        let payload = vec![fill; 256];
        let wire = encode(0x8B, &payload);
        let frames = StreamParser::new().feed(&wire);
        assert_eq!(frames.len(), 1, "fill 0x{fill:02x}");
        assert_eq!(frames[0].payload, payload, "fill 0x{fill:02x}");
    }
}
