//! Tests of the top-level chunks of a still WebP, and of WebPs that an
//! encoder wrote.
//!
//! The files in `encoded/` are 16 by 12 gradients that Chromium 160 wrote
//! with `canvas.toDataURL("image/webp", quality)`: `lossy.webp` at quality
//! 0.8, `lossy-alpha.webp` the same with an alpha gradient, which Chromium
//! writes as an `ALPH` chunk, and `lossless.webp` and `lossless-alpha.webp`
//! at quality 1. Each holds VP8X and an sRGB ICC profile.

use super::fixtures::{holds, webp_chunks};
use super::webp_frames::{ANIM, animated, anmf, frames, ids, riff, sub_chunk, vp8l, vp8x};
use crate::images::{Refused, clean};
use flare_core::clock::{elapsed, instant};
use image::ImageFormat;
use std::time::Duration;

const LOSSY: &[u8] = include_bytes!("encoded/lossy.webp");
const LOSSY_ALPHA: &[u8] = include_bytes!("encoded/lossy-alpha.webp");
const LOSSLESS: &[u8] = include_bytes!("encoded/lossless.webp");
const LOSSLESS_ALPHA: &[u8] = include_bytes!("encoded/lossless-alpha.webp");

/// The VP8X flag bit of a WebP with alpha.
const ALPHA_FLAG: u8 = 0b0001_0000;

/// The decoded pixels of a WebP, as RGBA.
fn pixels(webp: &[u8]) -> Vec<u8> {
    image::load_from_memory_with_format(webp, ImageFormat::WebP)
        .unwrap()
        .to_rgba8()
        .into_raw()
}

/// The chunk of a WebP with `id`, as a whole chunk with its header.
fn chunk_of(webp: &[u8], id: &[u8; 4]) -> Vec<u8> {
    let (_, data) = webp_chunks(webp)
        .into_iter()
        .find(|(found, _)| found == id)
        .unwrap();
    sub_chunk(id, &data, 0)
}

/// The VP8X flags byte of a WebP whose first chunk is VP8X.
fn vp8x_flags(webp: &[u8]) -> u8 {
    assert_eq!(&webp[12..16], b"VP8X");
    webp[20]
}

#[test]
fn webps_that_an_encoder_wrote_keep_their_pixels_and_alpha() {
    for (webp, alpha) in [
        (LOSSY, false),
        (LOSSY_ALPHA, true),
        (LOSSLESS, false),
        (LOSSLESS_ALPHA, true),
    ] {
        let cleaned = clean(webp).unwrap().bytes;
        assert_eq!(pixels(&cleaned), pixels(webp));
        assert_eq!(vp8x_flags(&cleaned) & ALPHA_FLAG != 0, alpha);
        assert_eq!(ids(&cleaned), ids(webp));
    }
}

#[test]
fn simple_and_animated_webps_built_from_an_encoders_bitstreams_keep_their_pixels() {
    for (webp, id) in [(LOSSY, b"VP8 "), (LOSSLESS, b"VP8L")] {
        let simple = riff(&[chunk_of(webp, id)]);
        let cleaned = clean(&simple).unwrap().bytes;
        assert_eq!(cleaned, simple);
        assert_eq!(pixels(&cleaned), pixels(webp));
    }
    let frame = anmf(
        &[
            chunk_of(LOSSY_ALPHA, b"ALPH"),
            chunk_of(LOSSY_ALPHA, b"VP8 "),
        ]
        .concat(),
    );
    let moving = animated(&[frame.clone(), frame]);
    let cleaned = clean(&moving).unwrap().bytes;
    assert_eq!(cleaned, moving);
    assert_eq!(frames(&cleaned).len(), 2);
}

#[test]
fn a_clear_alpha_flag_is_set_when_an_alph_chunk_is_kept_and_the_alpha_decodes() {
    let mut cleared = LOSSY_ALPHA.to_vec();
    cleared[20] &= !ALPHA_FLAG;
    let cleaned = clean(&cleared).unwrap().bytes;
    assert_ne!(vp8x_flags(&cleaned) & ALPHA_FLAG, 0);
    let decoded = pixels(&cleaned);
    assert_eq!(decoded, pixels(LOSSY_ALPHA));
    assert!(decoded.chunks(4).any(|pixel| pixel[3] < 128));
}

#[test]
fn many_distinct_unknown_chunk_ids_in_a_5_mib_file_are_cleaned_in_time() {
    let mut chunks = vec![chunk_of(LOSSLESS, b"VP8X"), chunk_of(LOSSLESS, b"VP8L")];
    let count = (5 * 1024 * 1024 - 64 - LOSSLESS.len()) / 8;
    for number in 0..u32::try_from(count).unwrap() {
        let [_, a, b, c] = number.to_be_bytes();
        chunks.push(sub_chunk(&[b'z', a, b, c], &[], 0));
    }
    let webp = riff(&chunks);
    assert!(webp.len() <= 5 * 1024 * 1024);
    let started = instant();
    let cleaned = clean(&webp).unwrap().bytes;
    assert!(elapsed(started) < Duration::from_secs(30));
    assert_eq!(ids(&cleaned), [*b"VP8L"]);
}

#[test]
fn a_still_webp_with_both_a_lossy_and_a_lossless_image_is_refused() {
    let lossy = chunk_of(LOSSY, b"VP8 ");
    let lossless = chunk_of(LOSSLESS, b"VP8L");
    let head = sub_chunk(b"VP8X", &vp8x(0), 0);
    for webp in [
        riff(&[lossy.clone(), lossless.clone()]),
        riff(&[lossless.clone(), lossy.clone()]),
        riff(&[head, lossy, lossless]),
    ] {
        assert_eq!(clean(&webp), Err(Refused::Unreadable));
    }
}

#[test]
fn an_alph_chunk_after_its_image_beside_a_lossless_image_or_with_no_vp8x_is_refused() {
    let alpha = chunk_of(LOSSY_ALPHA, b"ALPH");
    let lossy = chunk_of(LOSSY_ALPHA, b"VP8 ");
    let head = sub_chunk(b"VP8X", &vp8x(ALPHA_FLAG), 0);
    for webp in [
        riff(&[head.clone(), lossy.clone(), alpha.clone()]),
        riff(&[head, alpha.clone(), chunk_of(LOSSLESS, b"VP8L")]),
        riff(&[alpha, lossy]),
    ] {
        assert_eq!(clean(&webp), Err(Refused::Unreadable));
    }
}

#[test]
fn a_vp8x_that_is_not_the_first_chunk_is_refused() {
    let webp = riff(&[chunk_of(LOSSLESS, b"VP8L"), sub_chunk(b"VP8X", &vp8x(0), 0)]);
    assert_eq!(clean(&webp), Err(Refused::Unreadable));
}

#[test]
fn a_webp_with_no_vp8x_loses_anim_and_anmf_chunks() {
    let image = sub_chunk(b"VP8L", &vp8l(64), 0);
    let webp = riff(&[
        image.clone(),
        sub_chunk(b"ANIM", &ANIM, 0),
        anmf(&[image.as_slice(), &sub_chunk(b"XTRA", b"MARKER", 0)].concat()),
    ]);
    let cleaned = clean(&webp).unwrap().bytes;
    assert!(!holds(&cleaned, b"MARKER"));
    assert_eq!(ids(&cleaned), [*b"VP8L"]);
}
