//! Strips a WebP by allowlist of chunk ids with img-parts, and writes the
//! VP8X flag byte itself, because img-parts refreshes only the ICC and
//! EXIF flags and would leave the XMP flag set after its chunk is gone.
//!
//! img-parts reads an animation frame's `ANMF` chunk as plain data, so this
//! module rebuilds each frame itself from its 16-byte header and its `ALPH`,
//! `VP8 ` and `VP8L` sub-chunks, and drops every other sub-chunk.
//!
//! The chunks kept follow the VP8X animation flag: an animated WebP keeps
//! its `ANIM` and `ANMF` chunks and a still one its image chunks, which
//! must take one of the shapes a frame may take. Of each id but `ANMF`
//! only the first chunk is kept, and VP8X must come first; it is cut to its
//! ten defined bytes with its reserved bits and bytes written as zero.

use super::exif;
use img_parts::riff::RiffContent;
use img_parts::webp::{CHUNK_VP8X, WebP};
use img_parts::{Bytes, ImageEXIF};

/// The chunk ids a stripped still WebP keeps.
const STILL: [&[u8; 4]; 5] = [b"VP8 ", b"VP8L", b"VP8X", b"ALPH", b"ICCP"];

/// The chunk ids a stripped animated WebP keeps.
const ANIMATED: [&[u8; 4]; 4] = [b"VP8X", b"ANIM", b"ANMF", b"ICCP"];

/// The length of a VP8X chunk: a flag byte, three reserved bytes and the
/// canvas width and height.
const VP8X_LENGTH: usize = 10;

/// The VP8X flag bits that the format defines: ICC profile, alpha, EXIF,
/// XMP and animation. The other three are reserved and written as zero.
const VP8X_FLAGS: u8 = 0b0011_1110;

/// The VP8X flag bit of an animated WebP.
const ANIMATION_FLAG: u8 = 0b0000_0010;

/// The VP8X flag bit of a WebP with an `ALPH` chunk or an alpha channel.
const ALPHA_FLAG: u8 = 0b0001_0000;

/// The chunk ids that hold a still image or a frame's image.
const IMAGE: [&[u8; 4]; 3] = [b"ALPH", b"VP8 ", b"VP8L"];

/// The image chunk ids of a still WebP or an animation frame, in the
/// orders the WebP format allows: a lossless image alone, a lossy image
/// alone, or an alpha chunk followed by a lossy image.
const FRAME_SHAPES: [&[&[u8; 4]]; 3] = [&[b"VP8L"], &[b"VP8 "], &[b"ALPH", b"VP8 "]];

/// The length of an `ANMF` frame's header: its position, size, duration
/// and flags.
const FRAME_HEADER: usize = 16;

/// The bits of the last header byte that the format defines: blending and
/// disposal. The other six are reserved and written as zero.
const FRAME_FLAGS: u8 = 0b0000_0011;

/// The VP8X flag bit of an EXIF chunk.
const EXIF_FLAG: u8 = 0b0000_1000;

/// The VP8X flag bit of an XMP chunk.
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
        if IMAGE.iter().any(|image| image.as_slice() == id) {
            ids.push(<[u8; 4]>::try_from(id).ok()?);
            kept.extend_from_slice(header);
            kept.extend_from_slice(body);
            if size % 2 == 1 {
                kept.push(0);
            }
        }
    }
    shaped(&ids).then_some(kept)
}

/// Whether `ids`, the image chunk ids of a still WebP or a frame in their
/// order, take one of the [`FRAME_SHAPES`].
fn shaped(ids: &[[u8; 4]]) -> bool {
    FRAME_SHAPES.iter().any(|shape| {
        shape.len() == ids.len() && shape.iter().zip(ids).all(|(want, id)| **want == *id)
    })
}

/// `bytes` with only the first chunk of each id that [`STILL`] or
/// [`ANIMATED`] names, as the VP8X animation flag says, and every `ANMF`
/// chunk, each animation frame rebuilt by [`frame`], a new EXIF chunk
/// holding only the orientation when the original held one, and VP8X cut
/// to its defined bytes and flags, with the alpha flag set when an `ALPH`
/// chunk is kept. `None` when it does not parse, VP8X is short or not the
/// first chunk, a still image's chunks take none of the [`FRAME_SHAPES`],
/// an `ALPH` chunk has no VP8X, or a frame is refused.
pub(super) fn strip(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut webp = WebP::from_bytes(Bytes::copy_from_slice(bytes)).ok()?;
    let orientation = webp.exif().and_then(|tiff| exif::orientation(&tiff));
    let chunks = webp.chunks();
    let animated = match chunks.iter().position(|chunk| chunk.id() == CHUNK_VP8X) {
        Some(0) => {
            let data = chunks.first()?.content().data()?.get(..VP8X_LENGTH)?;
            Some(data.first()? & ANIMATION_FLAG != 0)
        }
        Some(_) => return None,
        None => None,
    };
    let kept: &[&[u8; 4]] = if animated == Some(true) {
        &ANIMATED
    } else {
        &STILL
    };
    let mut seen: Vec<[u8; 4]> = Vec::new();
    webp.chunks_mut().retain(|chunk| {
        let id = chunk.id();
        if !kept.iter().any(|kept_id| **kept_id == id) {
            return false;
        }
        let first = id == *b"ANMF" || !seen.contains(&id);
        if first && id != *b"ANMF" {
            seen.push(id);
        }
        first
    });
    let images: Vec<[u8; 4]> = webp
        .chunks()
        .iter()
        .map(|chunk| chunk.id())
        .filter(|id| IMAGE.iter().any(|image| **image == *id))
        .collect();
    let has_alpha = images.first() == Some(b"ALPH");
    if animated != Some(true) && (!shaped(&images) || (has_alpha && animated.is_none())) {
        return None;
    }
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
            let mut vp8x = data.get(..VP8X_LENGTH)?.to_vec();
            let (flags, rest) = vp8x.split_first_mut()?;
            let alpha_flag = if has_alpha { ALPHA_FLAG } else { 0 };
            *flags = (*flags & VP8X_FLAGS & !(EXIF_FLAG | XMP_FLAG)) | exif_flag | alpha_flag;
            rest.get_mut(..3)?.fill(0);
            *data = Bytes::from(vp8x);
        }
    }
    Some(webp.encoder().bytes().to_vec())
}
