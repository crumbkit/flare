//! Tests of the chunks of a WebP: each animation frame keeps its header and
//! its image sub-chunks in an order the format allows, with their padding,
//! and loses every other sub-chunk; the chunks kept follow the animation
//! flag, one of each id, and VP8X keeps only its defined bytes.

use super::fixtures::{holds, webp_chunks};
use crate::images::webp::frame;
use crate::images::{Refused, clean};
use image::codecs::webp::{WebPDecoder, WebPEncoder};
use image::{AnimationDecoder, RgbaImage};
use std::io::Cursor;

/// The word an unknown sub-chunk of a frame holds.
const FRAME_WORD: &[u8] = b"FRAMEMARKER";

/// The word an odd-sized unknown sub-chunk of a frame holds.
const ODD_WORD: &[u8] = b"ODDMARKER";

/// `id` and its little-endian size, `data` and a pad byte of `pad` when
/// `data` has an odd length.
pub(super) fn sub_chunk(id: &[u8; 4], data: &[u8], pad: u8) -> Vec<u8> {
    let size = u32::try_from(data.len()).unwrap().to_le_bytes();
    let mut bytes = [id.as_slice(), &size, data].concat();
    if data.len() % 2 == 1 {
        bytes.push(pad);
    }
    bytes
}

/// The VP8L bitstream of a 16 by 12 frame whose blue channel is `blue`.
pub(super) fn vp8l(blue: u8) -> Vec<u8> {
    let image = RgbaImage::from_fn(16, 12, |x, y| {
        image::Rgba([
            u8::try_from(x * 15).unwrap(),
            u8::try_from(y * 20).unwrap(),
            blue,
            255,
        ])
    });
    let mut bytes = Vec::new();
    WebPEncoder::new_lossless(&mut bytes)
        .encode(image.as_raw(), 16, 12, image::ExtendedColorType::Rgba8)
        .unwrap();
    let chunks = webp_chunks(&bytes);
    assert_eq!(&chunks[0].0, b"VP8L");
    chunks[0].1.clone()
}

/// An `ANMF` chunk of a 16 by 12 frame at the origin, shown for 100 ms,
/// whose sub-chunks are `sub_chunks`.
pub(super) fn anmf(sub_chunks: &[u8]) -> Vec<u8> {
    let mut header = vec![0; 6];
    header.extend_from_slice(&15_u32.to_le_bytes()[..3]);
    header.extend_from_slice(&11_u32.to_le_bytes()[..3]);
    header.extend_from_slice(&100_u32.to_le_bytes()[..3]);
    header.push(0);
    sub_chunk(b"ANMF", &[header.as_slice(), sub_chunks].concat(), 0)
}

/// The data of a VP8X chunk of a 16 by 12 canvas with `flags`.
pub(super) fn vp8x(flags: u8) -> Vec<u8> {
    let mut data = vec![flags, 0, 0, 0];
    data.extend_from_slice(&15_u32.to_le_bytes()[..3]);
    data.extend_from_slice(&11_u32.to_le_bytes()[..3]);
    data
}

/// The data of an `ANIM` chunk: a background colour and a loop count.
pub(super) const ANIM: [u8; 6] = [0; 6];

/// A WebP whose chunks are `chunks`.
pub(super) fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let body = chunks.concat();
    let size = u32::try_from(body.len() + 4).unwrap().to_le_bytes();
    [b"RIFF".as_slice(), &size, b"WEBP", &body].concat()
}

/// An animated 16 by 12 WebP whose frames are `frames`, each an `ANMF`.
pub(super) fn animated(frames: &[Vec<u8>]) -> Vec<u8> {
    let head = [
        sub_chunk(b"VP8X", &vp8x(0b0000_0010), 0),
        sub_chunk(b"ANIM", &ANIM, 0),
    ];
    riff(&[head.as_slice(), frames].concat())
}

/// The ids of the top-level chunks of a WebP.
pub(super) fn ids(webp: &[u8]) -> Vec<[u8; 4]> {
    webp_chunks(webp).into_iter().map(|(id, _)| id).collect()
}

/// The RGBA buffers of each frame of an animated WebP.
pub(super) fn frames(webp: &[u8]) -> Vec<Vec<u8>> {
    WebPDecoder::new(Cursor::new(webp))
        .unwrap()
        .into_frames()
        .collect_frames()
        .unwrap()
        .into_iter()
        .map(|frame| frame.into_buffer().into_raw())
        .collect()
}

/// The ids of the sub-chunks of a frame's data after its 16-byte header,
/// each with the offset of its id from the start of the data.
pub(super) fn sub_chunks(frame: &[u8]) -> Vec<([u8; 4], usize)> {
    let mut found = Vec::new();
    let mut at = 16;
    while at + 8 <= frame.len() {
        let id: [u8; 4] = frame[at..at + 4].try_into().unwrap();
        let size = u32::from_le_bytes(frame[at + 4..at + 8].try_into().unwrap());
        let size = usize::try_from(size).unwrap();
        found.push((id, at));
        at += 8 + size + size % 2;
    }
    assert_eq!(at, frame.len(), "the sub-chunks fill the frame");
    found
}

/// The RIFF size field of a WebP.
fn riff_size(webp: &[u8]) -> usize {
    usize::try_from(u32::from_le_bytes(webp[4..8].try_into().unwrap())).unwrap()
}

#[test]
fn an_animated_webp_frame_loses_an_unknown_sub_chunk_and_decodes_to_the_same_frames() {
    let (first, second) = (vp8l(64), vp8l(192));
    let plain = animated(&[
        anmf(&sub_chunk(b"VP8L", &first, 0)),
        anmf(&sub_chunk(b"VP8L", &second, 0)),
    ]);
    let tag = |image: &[u8]| {
        let parts = [
            sub_chunk(b"VP8L", image, 0),
            sub_chunk(b"XTRA", FRAME_WORD, 0),
        ];
        anmf(&parts.concat())
    };
    let tagged = animated(&[tag(&first), tag(&second)]);
    assert!(holds(&tagged, FRAME_WORD));
    let cleaned = clean(&tagged).unwrap().bytes;
    assert!(!holds(&cleaned, FRAME_WORD));
    assert_eq!(riff_size(&cleaned), cleaned.len() - 8);
    let kept: Vec<_> = webp_chunks(&cleaned)
        .into_iter()
        .filter(|(id, _)| id == b"ANMF")
        .collect();
    assert_eq!(kept.len(), 2);
    for (_, frame) in &kept {
        let ids: Vec<_> = sub_chunks(frame).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, [*b"VP8L"]);
    }
    assert_eq!(frames(&cleaned), frames(&plain));
}

#[test]
fn odd_sized_sub_chunks_in_a_frame_keep_their_padding() {
    let header = [7_u8; 16];
    let alpha = [&[0_u8][..], &[255; 192]].concat();
    let lossy = [1_u8, 2, 3, 4, 5];
    let data = [
        header.as_slice(),
        &sub_chunk(b"ALPH", &alpha, 0xAA),
        &sub_chunk(b"XTRA", ODD_WORD, 0xAA),
        &sub_chunk(b"VP8 ", &lossy, 0xAA),
    ]
    .concat();
    let kept = frame(&data).unwrap();
    let found = sub_chunks(&kept);
    let ids: Vec<_> = found.iter().map(|(id, _)| *id).collect();
    assert_eq!(ids, [*b"ALPH", *b"VP8 "]);
    for (_, at) in &found {
        assert_eq!(at % 2, 0, "each sub-chunk starts at an even offset");
    }
    let alpha_end = 16 + 8 + alpha.len();
    assert_eq!(&kept[24..alpha_end], alpha.as_slice());
    assert_eq!(kept[alpha_end], 0, "the pad byte is zero");
    assert_eq!(kept.last(), Some(&0), "the last pad byte is zero");
    let encoded = webp_chunks(include_bytes!("encoded/lossy-alpha.webp"));
    let part = |id: &[u8; 4]| {
        let (_, data) = encoded.iter().find(|(found, _)| found == id).unwrap();
        sub_chunk(id, data, 0)
    };
    let (alph, vp8) = (part(b"ALPH"), part(b"VP8 "));
    let odd = sub_chunk(b"XTRA", ODD_WORD, 0xAA);
    let tagged = animated(&[anmf(&[alph.as_slice(), &odd, &vp8].concat())]);
    let cleaned = clean(&tagged).unwrap().bytes;
    assert!(!holds(&cleaned, ODD_WORD));
    let plain = animated(&[anmf(&[alph, vp8].concat())]);
    assert_eq!(frames(&cleaned), frames(&plain));
}

#[test]
fn reserved_flag_bits_of_a_frame_are_written_as_zero() {
    for flags in [0xFF, 0b1010_1001] {
        let mut data: Vec<u8> = (1..=15).collect();
        data.push(flags);
        data.extend(sub_chunk(b"VP8L", &vp8l(64), 0));
        let kept = frame(&data).unwrap();
        assert_eq!(&kept[..15], &data[..15], "position, size and duration");
        assert_eq!(kept[15], flags & 0b0000_0011);
        assert_eq!(&kept[16..], &data[16..]);
    }
}

#[test]
fn each_sub_chunk_order_the_format_does_not_allow_is_refused() {
    let image = sub_chunk(b"VP8L", &[1, 2, 3], 0);
    let lossy = sub_chunk(b"VP8 ", &[1, 2, 3], 0);
    let alpha = sub_chunk(b"ALPH", &[1, 2, 3], 0);
    let orders: [&[&Vec<u8>]; 8] = [
        &[],
        &[&alpha],
        &[&alpha, &image],
        &[&lossy, &alpha],
        &[&image, &alpha],
        &[&image, &image],
        &[&lossy, &image],
        &[&alpha, &alpha, &lossy],
    ];
    for order in orders {
        let parts: Vec<u8> = order.iter().flat_map(|part| part.iter().copied()).collect();
        assert_eq!(frame(&[[0_u8; 16].as_slice(), &parts].concat()), None);
    }
}

#[test]
fn a_frame_shorter_than_its_header_is_refused() {
    assert_eq!(frame(&[0; 15]), None);
}

#[test]
fn a_frame_whose_sub_chunk_size_runs_past_its_end_is_refused() {
    let mut inner = sub_chunk(b"VP8L", &vp8l(64), 0);
    let size = u32::try_from(inner.len()).unwrap() * 4;
    inner[4..8].copy_from_slice(&size.to_le_bytes());
    assert_eq!(clean(&animated(&[anmf(&inner)])), Err(Refused::Unreadable));
}

#[test]
fn a_frame_with_no_image_sub_chunk_is_refused() {
    let only_extra = sub_chunk(b"XTRA", FRAME_WORD, 0);
    assert_eq!(
        clean(&animated(&[anmf(&only_extra)])),
        Err(Refused::Unreadable)
    );
}

#[test]
fn a_refused_second_frame_refuses_the_image() {
    let good = anmf(&sub_chunk(b"VP8L", &vp8l(64), 0));
    let bad = anmf(
        &[
            sub_chunk(b"VP8L", &vp8l(64), 0),
            sub_chunk(b"VP8L", FRAME_WORD, 0),
        ]
        .concat(),
    );
    assert!(clean(&animated(&[good.clone(), good.clone()])).is_ok());
    assert_eq!(clean(&animated(&[good, bad])), Err(Refused::Unreadable));
}

#[test]
fn a_still_webp_loses_anim_and_anmf_chunks() {
    let image = sub_chunk(b"VP8L", &vp8l(64), 0);
    let still = riff(&[
        sub_chunk(b"VP8X", &vp8x(0), 0),
        sub_chunk(b"ANIM", FRAME_WORD, 0),
        image.clone(),
        anmf(&[image.as_slice(), &sub_chunk(b"XTRA", ODD_WORD, 0)].concat()),
    ]);
    let cleaned = clean(&still).unwrap().bytes;
    assert!(!holds(&cleaned, FRAME_WORD));
    assert!(!holds(&cleaned, ODD_WORD));
    assert!(
        !ids(&cleaned)
            .iter()
            .any(|id| id == b"ANIM" || id == b"ANMF")
    );
    assert!(ids(&cleaned).contains(b"VP8L"));
}

#[test]
fn an_animated_webp_loses_its_top_level_image_chunks() {
    let frame = anmf(&sub_chunk(b"VP8L", &vp8l(64), 0));
    let tagged = riff(&[
        sub_chunk(b"VP8X", &vp8x(0b0000_0010), 0),
        sub_chunk(b"ANIM", &ANIM, 0),
        sub_chunk(b"VP8L", FRAME_WORD, 0),
        sub_chunk(b"ALPH", ODD_WORD, 0),
        frame,
    ]);
    let cleaned = clean(&tagged).unwrap().bytes;
    assert!(!holds(&cleaned, FRAME_WORD));
    assert!(!holds(&cleaned, ODD_WORD));
    assert_eq!(ids(&cleaned), [*b"VP8X", *b"ANIM", *b"ANMF"]);
}

#[test]
fn only_the_first_chunk_of_each_id_is_kept() {
    let frame = anmf(&sub_chunk(b"VP8L", &vp8l(64), 0));
    let tagged = riff(&[
        sub_chunk(b"VP8X", &vp8x(0b0000_0010), 0),
        sub_chunk(b"VP8X", FRAME_WORD, 0),
        sub_chunk(b"ANIM", &ANIM, 0),
        sub_chunk(b"ANIM", ODD_WORD, 0),
        frame.clone(),
        frame,
    ]);
    let cleaned = clean(&tagged).unwrap().bytes;
    assert!(!holds(&cleaned, FRAME_WORD));
    assert!(!holds(&cleaned, ODD_WORD));
    assert_eq!(ids(&cleaned), [*b"VP8X", *b"ANIM", *b"ANMF", *b"ANMF"]);
}

#[test]
fn vp8x_keeps_its_ten_defined_bytes_with_reserved_fields_zeroed_or_is_refused() {
    let mut long = vp8x(0b1100_0011);
    long[1..4].copy_from_slice(&[0xAA; 3]);
    long.extend_from_slice(FRAME_WORD);
    let frame = anmf(&sub_chunk(b"VP8L", &vp8l(64), 0));
    let with = |vp8x: &[u8]| {
        riff(&[
            sub_chunk(b"VP8X", vp8x, 0),
            sub_chunk(b"ANIM", &ANIM, 0),
            frame.clone(),
        ])
    };
    let cleaned = clean(&with(&long)).unwrap().bytes;
    assert!(!holds(&cleaned, FRAME_WORD));
    assert_eq!(webp_chunks(&cleaned)[0], (*b"VP8X", vp8x(0b0000_0010)));
    assert_eq!(clean(&with(&long[..9])), Err(Refused::Unreadable));
}
