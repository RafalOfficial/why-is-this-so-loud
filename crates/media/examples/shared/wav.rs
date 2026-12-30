//! Writes a sound to a file.
use std::path::Path;

fn write(p: &Path, kind: u16, bits: u16, data: &[u8]) -> std::io::Result<()> {
    let (rate, block) = (48_000u32, 2 * bits / 8);
    let mut b = vec![];
    b.extend(b"RIFF");
    b.extend((36 + data.len() as u32).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(kind.to_le_bytes());
    b.extend(2u16.to_le_bytes());
    b.extend(rate.to_le_bytes());
    b.extend((rate * block as u32).to_le_bytes());
    b.extend(block.to_le_bytes());
    b.extend(bits.to_le_bytes());
    b.extend(b"data");
    b.extend((data.len() as u32).to_le_bytes());
    b.extend(data);
    std::fs::write(p, b)
}
/// Exactly as it was made, 32 bit floating point.
#[allow(dead_code)]
pub fn save(p: &Path, x: &[[f32; 2]]) -> std::io::Result<()> {
    write(p, 3, 32, &x.iter().flatten().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>())
}
/// 16 bit, which every program reads. A trace of noise keeps the quiet ends smooth.
#[allow(dead_code)]
pub fn save16(p: &Path, x: &[[f32; 2]]) -> std::io::Result<()> {
    let mut r = media::clips::synth::Noise::new(12);
    write(p, 1, 16, &x.iter().flatten().flat_map(|v| ((*v as f64 * 32767.0 + (r.next() + r.next()) * 0.5).round().clamp(-32768.0, 32767.0) as i16).to_le_bytes()).collect::<Vec<_>>())
}
