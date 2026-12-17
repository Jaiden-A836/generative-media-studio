//! Audio file writers: WAV, AIFF, AU and RAW natively, other formats
//! through `ffmpeg` when it is installed.

use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use thiserror::Error;

use super::Stereo;

/// Failures while writing audio.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("cannot write {path}: {source}")]
    Io { path: PathBuf, source: io::Error },
    #[error("nothing to export: the buffer is empty")]
    Empty,
}

/// Result of an export, noting any fallback that happened.
#[derive(Debug, Clone)]
pub struct Exported {
    pub path: PathBuf,
    /// Set when the requested format needed `ffmpeg` and WAV was written.
    pub fallback_note: Option<String>,
}

fn io_err(path: &Path) -> impl FnOnce(io::Error) -> ExportError + '_ {
    move |source| ExportError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Swaps the extension of `path` for `ext`.
pub fn with_extension(path: &Path, ext: &str) -> PathBuf {
    path.with_extension(ext.trim_start_matches('.').to_ascii_lowercase())
}

fn to_i16(sample: f32) -> i16 {
    (f64::from(sample).clamp(-1.0, 1.0) * 32767.0) as i16
}

fn to_i24(sample: f32) -> i32 {
    (f64::from(sample).clamp(-1.0, 1.0) * 8_388_607.0) as i32
}

/// Interleaved little-endian PCM bytes at 16 or 24 bits.
fn pcm_little(audio: &Stereo, sampwidth: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(audio.len() * 2 * sampwidth as usize);
    for (l, r) in audio.left.iter().zip(&audio.right) {
        for s in [l, r] {
            if sampwidth == 3 {
                out.extend_from_slice(&to_i24(*s).to_le_bytes()[..3]);
            } else {
                out.extend_from_slice(&to_i16(*s).to_le_bytes());
            }
        }
    }
    out
}

fn pcm_big16(audio: &Stereo) -> Vec<u8> {
    let mut out = Vec::with_capacity(audio.len() * 4);
    for (l, r) in audio.left.iter().zip(&audio.right) {
        out.extend_from_slice(&to_i16(*l).to_be_bytes());
        out.extend_from_slice(&to_i16(*r).to_be_bytes());
    }
    out
}

/// Encodes a WAV file image in memory.
pub fn wav_bytes(audio: &Stereo, sample_rate: u32, sampwidth: u32) -> Vec<u8> {
    let width = if sampwidth == 3 { 3 } else { 2 };
    let data = pcm_little(audio, width);
    let block_align = 2 * width as u16;
    let mut out = Vec::with_capacity(44 + data.len());
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&2u16.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
    out.extend_from_slice(&block_align.to_le_bytes());
    out.extend_from_slice(&(width as u16 * 8).to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

/// IEEE 754 80-bit extended encoding of an integer sample rate.
fn extended_rate(rate: u32) -> [u8; 10] {
    let exponent = 31 - rate.max(1).leading_zeros();
    let mantissa = u64::from(rate.max(1)) << (63 - exponent);
    let mut out = [0u8; 10];
    out[..2].copy_from_slice(&((exponent + 16383) as u16).to_be_bytes());
    out[2..].copy_from_slice(&mantissa.to_be_bytes());
    out
}

/// Encodes a 16-bit AIFF file image in memory.
pub fn aiff_bytes(audio: &Stereo, sample_rate: u32) -> Vec<u8> {
    let pcm = pcm_big16(audio);
    let comm_size = 18u32;
    let ssnd_size = pcm.len() as u32 + 8;
    let form_size = 4 + (8 + comm_size) + (8 + ssnd_size);
    let mut out = Vec::with_capacity(12 + 26 + 16 + pcm.len());
    out.extend_from_slice(b"FORM");
    out.extend_from_slice(&form_size.to_be_bytes());
    out.extend_from_slice(b"AIFFCOMM");
    out.extend_from_slice(&comm_size.to_be_bytes());
    out.extend_from_slice(&2i16.to_be_bytes());
    out.extend_from_slice(&(audio.len() as u32).to_be_bytes());
    out.extend_from_slice(&16i16.to_be_bytes());
    out.extend_from_slice(&extended_rate(sample_rate));
    out.extend_from_slice(b"SSND");
    out.extend_from_slice(&ssnd_size.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&0u32.to_be_bytes());
    out.extend_from_slice(&pcm);
    out
}

/// Encodes a 16-bit linear AU file image in memory.
pub fn au_bytes(audio: &Stereo, sample_rate: u32) -> Vec<u8> {
    let pcm = pcm_big16(audio);
    let mut out = Vec::with_capacity(24 + pcm.len());
    out.extend_from_slice(b".snd");
    for field in [24u32, pcm.len() as u32, 3, sample_rate, 2] {
        out.extend_from_slice(&field.to_be_bytes());
    }
    out.extend_from_slice(&pcm);
    out
}

fn write_all(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir).map_err(io_err(dir))?;
    }
    let file = File::create(path).map_err(io_err(path))?;
    let mut writer = BufWriter::new(file);
    writer.write_all(bytes).map_err(io_err(path))?;
    writer.flush().map_err(io_err(path))
}

/// Writes `audio` to `path` in `format`, replacing the extension.
///
/// `wav`, `aiff`, `au` and `raw` are written natively. Anything else
/// (`mp3`, `ogg`, `flac`, ...) goes through `ffmpeg`; if it is missing or
/// fails, a WAV is written next to the requested path instead.
pub fn export_audio(
    path: &Path,
    audio: &Stereo,
    sample_rate: u32,
    format: &str,
    sampwidth: u32,
) -> Result<Exported, ExportError> {
    if audio.is_empty() {
        return Err(ExportError::Empty);
    }
    let format = format.trim_start_matches('.').to_ascii_lowercase();
    let target = with_extension(path, &format);
    let native = |bytes: Vec<u8>| -> Result<Exported, ExportError> {
        write_all(&target, &bytes)?;
        Ok(Exported {
            path: target.clone(),
            fallback_note: None,
        })
    };

    match format.as_str() {
        "wav" => native(wav_bytes(audio, sample_rate, sampwidth)),
        "raw" => native(pcm_little(audio, 2)),
        "aiff" | "aif" => native(aiff_bytes(audio, sample_rate)),
        "au" => native(au_bytes(audio, sample_rate)),
        _ => {
            let wav_path = with_extension(path, "wav");
            let temp = path.with_extension("vespera_tmp.wav");
            write_all(&temp, &wav_bytes(audio, sample_rate, sampwidth))?;
            let converted = Command::new("ffmpeg")
                .args(["-y", "-loglevel", "error", "-i"])
                .arg(&temp)
                .arg(&target)
                .stdin(Stdio::null())
                .status()
                .is_ok_and(|s| s.success());
            if converted {
                let _ = fs::remove_file(&temp);
                return Ok(Exported {
                    path: target,
                    fallback_note: None,
                });
            }
            fs::rename(&temp, &wav_path).map_err(io_err(&wav_path))?;
            Ok(Exported {
                path: wav_path.clone(),
                fallback_note: Some(format!(
                    "ffmpeg unavailable or failed for .{format}; saved WAV to {} instead",
                    wav_path.display()
                )),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frames: usize) -> Stereo {
        let wave: Vec<f32> = (0..frames).map(|i| (i as f32 * 0.1).sin() * 0.5).collect();
        Stereo {
            left: wave.clone(),
            right: wave,
        }
    }

    #[test]
    fn wav_header_is_well_formed() {
        for (width, bytes_per_frame) in [(2u32, 4usize), (3, 6)] {
            let bytes = wav_bytes(&tone(100), 48_000, width);
            assert_eq!(&bytes[..4], b"RIFF");
            assert_eq!(&bytes[8..16], b"WAVEfmt ");
            assert_eq!(bytes.len(), 44 + 100 * bytes_per_frame);
            let riff = u32::from_le_bytes(bytes[4..8].try_into().expect("4 bytes"));
            assert_eq!(riff as usize, bytes.len() - 8);
            let rate = u32::from_le_bytes(bytes[24..28].try_into().expect("4 bytes"));
            assert_eq!(rate, 48_000);
        }
    }

    #[test]
    fn aiff_extended_rate_matches_known_value() {
        assert_eq!(
            extended_rate(44_100),
            [0x40, 0x0E, 0xAC, 0x44, 0, 0, 0, 0, 0, 0]
        );
        let bytes = aiff_bytes(&tone(10), 44_100);
        assert_eq!(&bytes[..4], b"FORM");
        assert_eq!(&bytes[8..12], b"AIFF");
    }

    #[test]
    fn au_header_declares_pcm16() {
        let bytes = au_bytes(&tone(10), 16_000);
        assert_eq!(&bytes[..4], b".snd");
        assert_eq!(
            u32::from_be_bytes(bytes[12..16].try_into().expect("4 bytes")),
            3
        );
        assert_eq!(bytes.len(), 24 + 40);
    }

    #[test]
    fn exports_native_formats_to_disk() {
        let dir = std::env::temp_dir().join(format!("vespera_export_test_{}", std::process::id()));
        for fmt in ["wav", "aiff", "au", "raw"] {
            let out =
                export_audio(&dir.join("take.wav"), &tone(64), 16_000, fmt, 2).expect("export");
            assert!(out.path.exists(), "{fmt}");
            assert_eq!(out.path.extension().and_then(|e| e.to_str()), Some(fmt));
            assert!(out.fallback_note.is_none());
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn empty_buffers_are_rejected() {
        let err = export_audio(Path::new("x.wav"), &Stereo::default(), 16_000, "wav", 2);
        assert!(matches!(err, Err(ExportError::Empty)));
    }
}
