//! Strips a WebP by allowlist of chunk ids with img-parts, and writes the
//! VP8X flag byte itself, because img-parts refreshes only the ICC and
//! EXIF flags and would leave the XMP flag set after its chunk is gone.
//!
//! img-parts reads an animation frame's `ANMF` chunk as plain data, so this
//! module rebuilds each frame itself from its 16-byte header and its `ALPH`,
//! `VP8 ` and `VP8L` sub-chunks, and drops every other sub-chunk.

use super::exif;
use img_parts::riff::RiffContent;
use img_parts::webp::{CHUNK_VP8X, WebP};
use img_parts::{Bytes, ImageEXIF};

/// The chunk ids a stripped WebP keeps.
const KEPT: [&[u8; 4]; 7] = [
    b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ANIM", b"ANMF", b"ICCP",
];

/// The sub-chunk ids a stripped animation frame keeps, in the orders the
/// WebP format allows: a lossless image alone, a lossy image alone, or an
/// alpha sub-chunk followed by a lossy image.
const FRAME_SHAPES: [&[&[u8; 4]]; 3] = [&[b"VP8L"], &[b"VP8 "], &[b"ALPH", b"VP8 "]];

/// The length of an `ANMF` frame's header: its position, size, duration
/// and flags.
const FRAME_HEADER: usize = 16;

/// The bits of the last header byte that the format defines: blending and
/// disposal. The other six are reserved and written as zero.
const FRAME_FLAGS: u8 = 0b0000_0011;

/// The VP8X flag bits of an EXIF chunk and an XMP chunk.
const EXIF_FLAG: u8 = 0b0000_1000;
const XMP_FLAG: u8 = 0b0000_0100;

/// The data of an `ANMF` chunk with its header, its reserved flag bits
/// cleared, and its `ALPH`, `VP8 ` and `VP8L` sub-chunks, each odd-sized
/// one followed by a zero pad byte; `None` when the header is short, a
/// sub-chunk's size runs past the end, or those sub-chunks are not in one
/// of the [`FRAME_SHAPES`].
pub(super) fn frame(data: &[u8]) -> Option<Vec<u8>> {
    let mut kept = data.get(..FRAME_HEADER)?.to_vec();
    let flags = kept.last_mut()?;
    *flags &= FRAME_FLAGS;
    let mut ids = Vec::new();
    let mut at = FRAME_HEADER;
    while at < data.len() {
        let start = at.checked_add(8)?;
        let header = data.get(at..start)?;
        let (id, size) = header.split_at(4);
        let size = usize::try_from(u32::from_le_bytes(size.try_into().ok()?)).ok()?;
        let end = start.checked_add(size)?;
        let body = data.get(start..end)?;
        at = end.checked_add(size % 2)?;
        if matches!(id, b"ALPH" | b"VP8 " | b"VP8L") {
            ids.push(id);
            kept.extend_from_slice(header);
            kept.extend_from_slice(body);
            if size % 2 == 1 {
                kept.push(0);
            }
        }
    }
    let shaped = FRAME_SHAPES.iter().any(|shape| {
        shape.len() == ids.len()
            && shape
                .iter()
                .zip(&ids)
                .all(|(want, id)| want.as_slice() == *id)
    });
    shaped.then_some(kept)
}

/// `bytes` with every chunk but the allowlist's dropped, each animation
/// frame rebuilt by [`frame`], a new EXIF chunk holding only the
/// orientation when the original held one, and the VP8X flags saying so;
/// `None` when it does not parse or a frame is refused.
pub(super) fn strip(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut webp = WebP::from_bytes(Bytes::copy_from_slice(bytes)).ok()?;
    let orientation = webp.exif().and_then(|tiff| exif::orientation(&tiff));
    webp.chunks_mut()
        .retain(|chunk| KEPT.iter().any(|id| **id == chunk.id()));
    for chunk in webp.chunks_mut() {
        if chunk.id() != *b"ANMF" {
            continue;
        }
        if let RiffContent::Data(data) = chunk.content_mut() {
            *data = Bytes::from(frame(data)?);
        }
    }
    webp.set_exif(orientation.map(|value| Bytes::from(exif::minimal(value))));
    let exif_flag = if orientation.is_some() { EXIF_FLAG } else { 0 };
    for chunk in webp.chunks_mut() {
        if chunk.id() != CHUNK_VP8X {
            continue;
        }
        if let RiffContent::Data(data) = chunk.content_mut() {
            let mut flags = data.to_vec();
            if let Some(first) = flags.first_mut() {
                *first = (*first & !(EXIF_FLAG | XMP_FLAG)) | exif_flag;
            }
            *data = Bytes::from(flags);
        }
    }
    Some(webp.encoder().bytes().to_vec())
}
