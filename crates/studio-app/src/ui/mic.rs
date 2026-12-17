//! Live microphone capture for the assistant (cpal), kept in memory then encoded as WAV for Voxtral.
//! Nothing is written to disk and nothing leaves the computer until the user stops the recording.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::{Arc, Mutex};

/// Recording stops growing after five minutes (memory bound).
const MAX_SECONDS: usize = 300;

pub(super) struct Recording {
    // The stream must stay alive while recording; dropping it stops the capture.
    _stream: cpal::Stream,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    channels: u16,
    pub started: std::time::Instant,
}

impl Recording {
    pub(super) fn start() -> Result<Self, String> {
        let device = cpal::default_host()
            .default_input_device()
            .ok_or("Aucun micro détecté. Branchez-en un ou autorisez l’accès au micro.")?;
        let config = device
            .default_input_config()
            .map_err(|e| format!("Micro indisponible : {e}"))?;
        let (rate, channels) = (config.sample_rate(), config.channels());
        let samples = Arc::new(Mutex::new(Vec::new()));
        let max = MAX_SECONDS * rate as usize * channels as usize;
        let sink = samples.clone();
        let err = |e| eprintln!("micro : {e}");
        let push = move |data: &mut dyn Iterator<Item = f32>| {
            if let Ok(mut s) = sink.lock() {
                let room = max.saturating_sub(s.len());
                s.extend(data.take(room));
            }
        };
        let stream = match config.sample_format() {
            cpal::SampleFormat::F32 => device.build_input_stream(
                config.into(),
                move |d: &[f32], _: &_| push(&mut d.iter().copied()),
                err,
                None,
            ),
            cpal::SampleFormat::I16 => device.build_input_stream(
                config.into(),
                move |d: &[i16], _: &_| push(&mut d.iter().map(|&v| v as f32 / 32768.0)),
                err,
                None,
            ),
            cpal::SampleFormat::U16 => device.build_input_stream(
                config.into(),
                move |d: &[u16], _: &_| {
                    push(&mut d.iter().map(|&v| (v as f32 - 32768.0) / 32768.0))
                },
                err,
                None,
            ),
            other => return Err(format!("Format du micro non pris en charge ({other:?}).")),
        }
        .map_err(|e| format!("Accès au micro refusé ou impossible : {e}"))?;
        stream
            .play()
            .map_err(|e| format!("Le micro n’a pas démarré : {e}"))?;
        Ok(Self {
            _stream: stream,
            samples,
            rate,
            channels,
            started: std::time::Instant::now(),
        })
    }

    /// Stops the capture and returns a WAV file (mono, 16 bits).
    pub(super) fn finish(self) -> Vec<u8> {
        let samples = self.samples.lock().map(|s| s.clone()).unwrap_or_default();
        wav_mono16(&samples, self.channels, self.rate)
    }
}

/// Mixes interleaved channels down to mono and encodes 16-bit PCM WAV.
pub(super) fn wav_mono16(interleaved: &[f32], channels: u16, rate: u32) -> Vec<u8> {
    let ch = channels.max(1) as usize;
    let pcm: Vec<i16> = interleaved
        .chunks(ch)
        .map(|f| (f.iter().sum::<f32>() / f.len() as f32).clamp(-1.0, 1.0))
        .map(|v| (v * i16::MAX as f32) as i16)
        .collect();
    let data_len = (pcm.len() * 2) as u32;
    let mut w = Vec::with_capacity(44 + data_len as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data_len).to_le_bytes());
    w.extend_from_slice(b"WAVEfmt ");
    w.extend_from_slice(&16u32.to_le_bytes());
    w.extend_from_slice(&1u16.to_le_bytes()); // PCM
    w.extend_from_slice(&1u16.to_le_bytes()); // mono
    w.extend_from_slice(&rate.to_le_bytes());
    w.extend_from_slice(&(rate * 2).to_le_bytes());
    w.extend_from_slice(&2u16.to_le_bytes());
    w.extend_from_slice(&16u16.to_le_bytes());
    w.extend_from_slice(b"data");
    w.extend_from_slice(&data_len.to_le_bytes());
    for s in pcm {
        w.extend_from_slice(&s.to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    #[test]
    fn stereo_is_mixed_to_a_valid_mono_wav() {
        let w = super::wav_mono16(&[1.0, 0.0, -1.0, -1.0, 2.0, 2.0], 2, 48_000);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(u32::from_le_bytes(w[24..28].try_into().unwrap()), 48_000);
        assert_eq!(u32::from_le_bytes(w[40..44].try_into().unwrap()), 6);
        let s: Vec<i16> = w[44..]
            .chunks(2)
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect();
        assert_eq!(
            s,
            vec![i16::MAX / 2, -i16::MAX, i16::MAX],
            "averaged and clamped"
        );
    }
}
