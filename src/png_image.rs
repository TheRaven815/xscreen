//! Shared limits and pixel conversions for files and clipboard PNGs.
use std::io::{BufRead, BufReader, Cursor, Read, Seek};
use std::path::Path;

pub const MAX_BYTES: usize = 256 * 1024 * 1024;
pub const MAX_PIXELS: u64 = 40_000_000;
const UNAVAILABLE: &str = "Image unavailable. File may be damaged, moved, or exceed 40 megapixels.";

fn open(path: &Path) -> std::io::Result<std::fs::File> {
    let file = std::fs::File::open(path)?;
    if file.metadata()?.len() > MAX_BYTES as u64 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}

pub fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    open(path)
        .and_then(|file| file.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|_| UNAVAILABLE.to_owned())?;
    if bytes.len() > MAX_BYTES {
        return Err(UNAVAILABLE.into());
    }
    Ok(bytes)
}

pub fn decode_rgba(path: &Path) -> Result<(Vec<u8>, [usize; 2]), String> {
    open(path)
        .ok()
        .and_then(|file| decode(BufReader::new(file)))
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

pub fn decode_bgra(path: &Path) -> Result<(Vec<u8>, [u32; 2]), String> {
    decode_rgba(path).map(to_bgra)
}

pub fn decode_bytes(bytes: &[u8]) -> Result<(Vec<u8>, [u32; 2]), String> {
    if bytes.len() > MAX_BYTES {
        return Err(UNAVAILABLE.into());
    }
    decode(Cursor::new(bytes))
        .map(to_bgra)
        .ok_or_else(|| UNAVAILABLE.to_owned())
}

fn to_bgra((mut pixels, [w, h]): (Vec<u8>, [usize; 2])) -> (Vec<u8>, [u32; 2]) {
    for px in pixels.as_chunks_mut::<4>().0 {
        px.swap(0, 2);
    }
    (pixels, [w as u32, h as u32])
}

fn decode(input: impl BufRead + Seek) -> Option<(Vec<u8>, [usize; 2])> {
    let mut decoder = png::Decoder::new(input);
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    decoder.set_limits(png::Limits { bytes: MAX_BYTES });
    let header = decoder.read_header_info().ok()?;
    let (w, h) = (header.width, header.height);
    let pixels = u64::from(w) * u64::from(h);
    if !(1..=MAX_PIXELS).contains(&pixels) {
        return None;
    }
    let mut reader = decoder.read_info().ok()?;
    let size = reader.output_buffer_size().filter(|&n| n <= MAX_BYTES)?;
    let mut buf = vec![0; size];
    let info = reader.next_frame(&mut buf).ok()?;
    // A partial APNG frame is not a full canvas.
    if (info.width, info.height) != (w, h) || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    let dimensions = [w as usize, h as usize];
    buf.truncate(info.buffer_size());
    let channels = info.color_type.samples();
    if buf.len() != pixels as usize * channels {
        return None;
    }
    if info.color_type == png::ColorType::Rgba {
        return Some((buf, dimensions));
    }
    let mut rgba = Vec::with_capacity(pixels as usize * 4);
    for src in buf.chunks_exact(channels) {
        let pixel = match *src {
            [r, g, b] => [r, g, b, 255],
            [v, a] => [v, v, v, a],
            [v] if info.color_type == png::ColorType::Grayscale => [v, v, v, 255],
            _ => return None,
        };
        rgba.extend_from_slice(&pixel);
    }
    Some((rgba, dimensions))
}
