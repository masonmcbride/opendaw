//! Stream stereo float samples with a bounded working buffer.
use super::{Result, manifold::RATE};

pub(super) fn write_wav(
    frames: u32,
    mut write: impl FnMut(&[u8]) -> Result<()>,
    mut fill: impl FnMut(u32, &mut [[f64; 2]]),
) -> Result<()> {
    let bytes = frames.checked_mul(8).filter(|&n| n <= u32::MAX - 50).ok_or("WAV too large")?;

    write(b"RIFF")?;
    write(&(bytes + 50).to_le_bytes())?;
    write(b"WAVEfmt \x12\0\0\0\x03\0\x02\0")?;
    write(&RATE.to_le_bytes())?;
    write(&(RATE * 8).to_le_bytes())?;
    write(b"\x08\0\x20\0\0\0fact\x04\0\0\0")?;
    write(&frames.to_le_bytes())?;
    write(b"data")?;
    write(&bytes.to_le_bytes())?;

    const BLOCK: usize = 1024;
    for offset in (0..frames).step_by(BLOCK) {
        let len = BLOCK.min((frames - offset) as usize);
        let mut mix = [[0.0; 2]; BLOCK];
        fill(offset, &mut mix[..len]);
        let mut pcm = [0u8; BLOCK * 8];
        for (dst, &sample) in pcm.chunks_exact_mut(4).zip(mix[..len].iter().flatten()) {
            dst.copy_from_slice(&(sample as f32).to_le_bytes());
        }
        write(&pcm[..len * 8])?;
    }
    Ok(())
}
