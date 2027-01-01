use anyhow::{Context, Result, ensure};

const MAX_SAMPLES: usize = 8_000;
const PCM_FORMAT: [u8; 16] = [
    1, 0, // PCM
    1, 0, // Mono
    0x40, 0x1f, 0, 0, // 8,000 samples per second
    0x40, 0x1f, 0, 0, // 8,000 bytes per second
    1, 0, // One byte per sample frame
    8, 0, // Eight bits per sample
];

/// Imports up to one second of unsigned 8-bit mono PCM at 8 kHz.
/// Returns a Windows-compatible RIFF WAVE containing only `fmt ` and `data`.
pub fn import(bytes: &[u8]) -> Result<Vec<u8>> {
    let Some((header, mut chunks)) = bytes.split_at_checked(12) else {
        anyhow::bail!("truncated RIFF WAVE header");
    };
    ensure!(
        &header[..4] == b"RIFF" && &header[8..] == b"WAVE",
        "expected a RIFF WAVE file"
    );
    let riff_size = u32::from_le_bytes(header[4..8].try_into()?) as usize;
    ensure!(riff_size == bytes.len() - 8, "invalid RIFF size");

    let mut have_format = false;
    let mut samples = None;
    while !chunks.is_empty() {
        let (header, remaining) = chunks
            .split_at_checked(8)
            .context("truncated WAVE chunk header")?;
        let size = u32::from_le_bytes(header[4..8].try_into()?) as usize;
        let (payload, remaining) = remaining
            .split_at_checked(size)
            .context("truncated WAVE chunk payload")?;
        chunks = remaining;
        if !size.is_multiple_of(2) {
            chunks = chunks
                .strip_prefix(&[0])
                .context("missing or nonzero WAVE chunk padding")?;
        }

        match &header[..4] {
            b"fmt " => {
                ensure!(!have_format, "duplicate WAVE format chunk");
                ensure!(
                    payload == PCM_FORMAT || payload.strip_suffix(&[0, 0]) == Some(&PCM_FORMAT),
                    "expected unsigned 8-bit mono PCM at 8 kHz"
                );
                have_format = true;
            }
            b"data" => {
                ensure!(have_format, "WAVE data precedes its format chunk");
                ensure!(samples.is_none(), "duplicate WAVE data chunk");
                ensure!(
                    (1..=MAX_SAMPLES).contains(&size),
                    "expected 1 to {MAX_SAMPLES} WAVE samples"
                );
                samples = Some(payload);
            }
            _ => {}
        }
    }

    let samples = samples.context("missing WAVE data chunk")?;
    let padding = samples.len() % 2;
    let mut wav = Vec::with_capacity(44 + samples.len() + padding);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + samples.len() + padding) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&(PCM_FORMAT.len() as u32).to_le_bytes());
    wav.extend_from_slice(&PCM_FORMAT);
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(samples.len() as u32).to_le_bytes());
    wav.extend_from_slice(samples);
    if padding != 0 {
        wav.push(0);
    }
    Ok(wav)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn riff(chunks: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
        let mut bytes = b"RIFF\0\0\0\0WAVE".to_vec();
        for (id, payload) in chunks {
            bytes.extend_from_slice(*id);
            bytes.extend_from_slice(&(payload.len() as u32).to_le_bytes());
            bytes.extend_from_slice(payload);
            if !payload.len().is_multiple_of(2) {
                bytes.push(0);
            }
        }
        update_riff_size(&mut bytes);
        bytes
    }

    fn update_riff_size(bytes: &mut [u8]) {
        let size = (bytes.len() - 8) as u32;
        bytes[4..8].copy_from_slice(&size.to_le_bytes());
    }

    #[test]
    fn strips_extra_chunks_and_normalizes_extended_pcm() {
        let mut extended = PCM_FORMAT.to_vec();
        extended.extend_from_slice(&[0, 0]);
        let input = riff(&[
            (b"JUNK", b"abc"),
            (b"fmt ", &extended),
            (b"data", &[0, 128, 255]),
            (b"LIST", b"INFO"),
        ]);
        let canonical = b"RIFF\x28\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x40\x1f\0\0\x40\x1f\0\0\x01\0\x08\0data\x03\0\0\0\0\x80\xff\0";
        assert_eq!(import(&input).unwrap(), canonical);
        assert_eq!(import(canonical).unwrap(), canonical);
    }

    #[test]
    fn accepts_one_second_and_rejects_out_of_range_sample_counts() {
        let exact = riff(&[(b"fmt ", &PCM_FORMAT), (b"data", &[128; 8_000])]);
        assert_eq!(import(&exact).unwrap(), exact);
        for samples in [&[][..], &[128; 8_001][..]] {
            assert!(import(&riff(&[(b"fmt ", &PCM_FORMAT), (b"data", samples)])).is_err());
        }
    }

    #[test]
    fn rejects_invalid_format_fields_and_lengths() {
        for offset in [0, 2, 4, 8, 12, 14] {
            let mut format = PCM_FORMAT;
            format[offset] ^= 1;
            assert!(import(&riff(&[(b"fmt ", &format), (b"data", &[128])])).is_err());
        }
        let mut extended = PCM_FORMAT.to_vec();
        extended.extend_from_slice(&[1, 0]);
        for format in [&PCM_FORMAT[..15], &extended[..17], &extended[..]] {
            assert!(import(&riff(&[(b"fmt ", format), (b"data", &[128])])).is_err());
        }
    }

    #[test]
    fn rejects_missing_duplicate_or_misordered_chunks() {
        let format = (b"fmt ", &PCM_FORMAT[..]);
        let data = (b"data", &[128][..]);
        for chunks in [
            &[format][..],
            &[data][..],
            &[format, format, data][..],
            &[format, data, data][..],
            &[data, format][..],
        ] {
            assert!(import(&riff(chunks)).is_err());
        }
    }

    #[test]
    fn rejects_bad_sizes_and_padding() {
        let valid = riff(&[(b"fmt ", &PCM_FORMAT), (b"data", &[128])]);
        for cut in 0..valid.len() {
            assert!(import(&valid[..cut]).is_err());
        }

        let mut bad_form = valid.clone();
        bad_form[8..12].copy_from_slice(b"AVI ");
        assert!(import(&bad_form).is_err());

        let mut oversized_chunk = valid.clone();
        oversized_chunk[40..44].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(import(&oversized_chunk).is_err());

        let mut missing_padding = valid.clone();
        missing_padding.pop();
        update_riff_size(&mut missing_padding);
        assert!(import(&missing_padding).is_err());

        let mut bad_padding = valid.clone();
        *bad_padding.last_mut().unwrap() = 1;
        assert!(import(&bad_padding).is_err());

        let mut partial_header = valid;
        partial_header.extend_from_slice(b"JUNK");
        update_riff_size(&mut partial_header);
        assert!(import(&partial_header).is_err());
    }
}
