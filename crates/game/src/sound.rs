//! Plays the sounds of mods. The game has none of its own yet.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use rodio::buffer::SamplesBuffer;
use rodio::{DeviceSinkBuilder, DeviceSinkError, MixerDeviceSink, Source};

/// Sounds at once. More are only noise.
const MOST: usize = 16;
/// Between two starts of the same one.
const PAUSE: Duration = Duration::from_millis(120);

#[derive(Default)]
pub struct Speaker {
    /// Opened for the first sound; the error stays if there's no device.
    device: Option<Result<MixerDeviceSink, DeviceSinkError>>,
    /// When those that play end.
    ends: Vec<Instant>,
    started: HashMap<String, Instant>,
}

impl Speaker {
    pub fn play(&mut self, name: &str, sound: &SamplesBuffer) {
        let now = Instant::now();
        self.ends.retain(|&end| end > now);
        if self.ends.len() >= MOST || self.started.get(name).is_some_and(|&last| now - last < PAUSE) {
            return;
        }
        let device = self.device.get_or_insert_with(|| {
            let mut device = DeviceSinkBuilder::open_default_sink()?;
            device.log_on_drop(false);
            Ok(device)
        });
        let Ok(device) = device else { return };
        device.mixer().add(sound.clone().amplify(0.5));
        self.ends.push(now + sound.total_duration().unwrap_or_default());
        self.started.insert(name.to_owned(), now);
    }
}
