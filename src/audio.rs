//! Song playback for the storyboard, plus waveform peaks decoded in the background.

use crate::data::media_dir;
use rodio::{Decoder, OutputStream, OutputStreamHandle, Sink, Source};
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const AUDIO_EXT: [&str; 7] = ["mp3", "wav", "flac", "ogg", "m4a", "aac", "aiff"];

pub fn is_audio(p: &std::path::Path) -> bool {
    p.extension().map(|e| AUDIO_EXT.contains(&e.to_string_lossy().to_lowercase().as_str())).unwrap_or(false)
}

#[derive(Clone)]
pub enum Wave {
    Loading,
    /// peak per 10 ms, 0..1, and the length in seconds
    Ready(Arc<Vec<f32>>, f32),
    Failed,
}

pub const PEAKS_PER_SEC: f32 = 100.0;

#[derive(Default)]
pub struct Audio {
    stream: Option<(OutputStream, OutputStreamHandle)>,
    /// one sink per audio clip that is sounding; rodio mixes them
    sinks: HashMap<u64, Sink>,
    waves: HashMap<String, Arc<Mutex<Wave>>>,
    pub error: Option<String>,
}

impl Audio {
    fn handle(&mut self) -> Option<&OutputStreamHandle> {
        if self.stream.is_none() {
            match OutputStream::try_default() {
                Ok(s) => self.stream = Some(s),
                Err(e) => {
                    self.error = Some(format!("No audio output: {e}"));
                    return None;
                }
            }
        }
        self.stream.as_ref().map(|s| &s.1)
    }

    /// Start clip `id` playing `name` from `at` seconds into the file.
    pub fn play(&mut self, id: u64, name: &str, at: f32, volume: f32) {
        self.stop(id);
        let path = media_dir().join(name);
        let Ok(file) = File::open(&path) else {
            self.error = Some("An audio file is missing from the media folder".into());
            return;
        };
        let Ok(dec) = Decoder::new(BufReader::new(file)) else {
            self.error = Some("This audio format could not be read".into());
            return;
        };
        let Some(h) = self.handle() else { return };
        let Ok(sink) = Sink::try_new(h) else { return };
        sink.append(dec);
        if at > 0.0 {
            let _ = sink.try_seek(Duration::from_secs_f32(at));
        }
        sink.set_volume(volume);
        sink.play();
        self.sinks.insert(id, sink);
    }

    pub fn stop(&mut self, id: u64) {
        if let Some(s) = self.sinks.remove(&id) {
            s.stop();
        }
    }

    pub fn stop_all(&mut self) {
        for (_, s) in self.sinks.drain() {
            s.stop();
        }
    }

    pub fn is_live(&self, id: u64) -> bool {
        self.sinks.contains_key(&id)
    }

    pub fn live_ids(&self) -> Vec<u64> {
        self.sinks.keys().copied().collect()
    }

    pub fn set_volume(&self, id: u64, v: f32) {
        if let Some(s) = self.sinks.get(&id) {
            s.set_volume(v);
        }
    }

    pub fn wave(&mut self, ctx: &eframe::egui::Context, name: &str) -> Wave {
        if let Some(w) = self.waves.get(name) {
            return w.lock().map(|w| w.clone()).unwrap_or(Wave::Failed);
        }
        let slot = Arc::new(Mutex::new(Wave::Loading));
        self.waves.insert(name.to_string(), slot.clone());
        let path = media_dir().join(name);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = decode_peaks(&path);
            if let Ok(mut s) = slot.lock() {
                *s = match result {
                    Some((p, d)) => Wave::Ready(Arc::new(p), d),
                    None => Wave::Failed,
                };
            }
            ctx.request_repaint();
        });
        Wave::Loading
    }
}

fn decode_peaks(path: &std::path::Path) -> Option<(Vec<f32>, f32)> {
    let dec = Decoder::new(BufReader::new(File::open(path).ok()?)).ok()?;
    let channels = dec.channels().max(1) as usize;
    let rate = dec.sample_rate().max(1) as usize;
    let per_bucket = (rate * channels) / PEAKS_PER_SEC as usize;
    let mut peaks = Vec::new();
    let mut cur = 0f32;
    let mut n = 0usize;
    let mut total = 0usize;
    for s in dec.convert_samples::<f32>() {
        let a = s.abs();
        if a > cur {
            cur = a;
        }
        n += 1;
        total += 1;
        if n >= per_bucket.max(1) {
            peaks.push(cur.min(1.0));
            cur = 0.0;
            n = 0;
        }
    }
    if n > 0 {
        peaks.push(cur.min(1.0));
    }
    let secs = total as f32 / (rate * channels) as f32;
    // normalise so quiet masters still read
    let max = peaks.iter().cloned().fold(0.0f32, f32::max).max(0.05);
    for p in peaks.iter_mut() {
        *p /= max;
    }
    Some((peaks, secs))
}
