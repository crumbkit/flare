//! Tests of the frames of an animated WebP: each frame keeps its header and
//! its image sub-chunks in an order the format allows, with their padding,
//! and loses every other sub-chunk.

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
fn sub_chunk(id: &[u8; 4], data: &[u8], pad: u8) -> Vec<u8> {
    let size = u32::try_from(data.len()).unwrap().to_le_bytes();
    let mut bytes = [id.as_slice(), &size, data].concat();
    if data.len() % 2 == 1 {
        bytes.push(pad);
    }
    bytes
}

/// The VP8L bitstream of a 16 by 12 frame whose blue channel is `blue`.
fn vp8l(blue: u8) -> Vec<u8> {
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
fn anmf(sub_chunks: &[u8]) -> Vec<u8> {
    let mut header = vec![0; 6];
    header.extend_from_slice(&15_u32.to_le_bytes()[..3]);
    header.extend_from_slice(&11_u32.to_le_bytes()[..3]);
    header.extend_from_slice(&100_u32.to_le_bytes()[..3]);
    header.push(0);
    sub_chunk(b"ANMF", &[header.as_slice(), sub_chunks].concat(), 0)
}

/// An animated 16 by 12 WebP whose frames are `frames`, each an `ANMF`.
fn animated(frames: &[Vec<u8>]) -> Vec<u8> {
    let mut vp8x = vec![0b0000_0010, 0, 0, 0];
    vp8x.extend_from_slice(&15_u32.to_le_bytes()[..3]);
    vp8x.extend_from_slice(&11_u32.to_le_bytes()[..3]);
    let body = [
        sub_chunk(b"VP8X", &vp8x, 0),
        sub_chunk(b"ANIM", &[0, 0, 0, 0, 0, 0], 0),
        frames.concat(),
    ]
    .concat();
    let size = u32::try_from(body.len() + 4).unwrap().to_le_bytes();
    [b"RIFF".as_slice(), &size, b"WEBP", &body].concat()
}

/// The RGBA buffers of each frame of an animated WebP.
fn frames(webp: &[u8]) -> Vec<Vec<u8>> {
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
fn sub_chunks(frame: &[u8]) -> Vec<([u8; 4], usize)> {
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
    let tagged = animated(&[
        anmf(
            &[
                sub_chunk(b"VP8L", &first, 0),
                sub_chunk(b"XTRA", FRAME_WORD, 0),
            ]
            .concat(),
        ),
        anmf(
            &[
                sub_chunk(b"VP8L", &second, 0),
                sub_chunk(b"XTRA", FRAME_WORD, 0),
            ]
            .concat(),
        ),
    ]);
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
fn odd_sized_sub_chunks_in_a_frame_keep_a_zero_pad_byte_and_reserved_flag_bits_are_cleared() {
    let mut header = vec![7; 15];
    header.push(0xFF);
    let alpha = [&[0_u8][..], &[255; 192]].concat();
    let lossy = [1_u8, 2, 3, 4, 5];
    let data = [
        header.as_slice(),
        &sub_chunk(b"ALPH", &alpha, 0xAA),
        &sub_chunk(b"XTRA", ODD_WORD, 0xAA),
        &sub_chunk(b"VP8 ", &lossy, 0xAA),
    ]
    .concat();
    let mut expected = vec![7; 15];
    expected.push(0b0000_0011);
    expected.extend(sub_chunk(b"ALPH", &alpha, 0));
    expected.extend(sub_chunk(b"VP8 ", &lossy, 0));
    assert_eq!(frame(&data), Some(expected));
}

#[test]
fn a_frame_with_a_second_image_sub_chunk_or_alpha_after_its_image_is_refused() {
    let first = sub_chunk(b"VP8L", &vp8l(64), 0);
    for extra in [
        sub_chunk(b"VP8L", FRAME_WORD, 0),
        sub_chunk(b"VP8 ", FRAME_WORD, 0),
        sub_chunk(b"ALPH", FRAME_WORD, 0),
    ] {
        let tagged = animated(&[anmf(&[first.as_slice(), &extra].concat())]);
        assert_eq!(clean(&tagged), Err(Refused::Unreadable));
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
