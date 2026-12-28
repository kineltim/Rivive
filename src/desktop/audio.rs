//! Game sound indices follow datasrc/content.py. The bundled samples are
//! signed 16-bit mono at 24 kHz. Mix into the device's negotiated format.
use super::assets::{AUDIO, SOUND_SETS};
use super::scene::Ambient;
const MUSIC: &[u8] = include_bytes!("../../assets/music.pcm");
const MENU: usize = 40;
use anyhow::{Context, Result, bail};
use cpal::{
    FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use glam::Vec2;
use rivive::SoundEvent;
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU32, Ordering},
    mpsc::{Receiver, SyncSender, sync_channel},
};
use std::time::{Duration, Instant};

pub(super) fn race_sounds(client: &rivive::Client) -> bool {
    let info = client
        .snapshot()
        .and_then(|s| s.extended(rivive::snapshot::GAME_INFO_EX).next());
    race_mode(
        info.map_or(&[], |(_, data)| data),
        client
            .server_info
            .as_ref()
            .map_or("", |s| s.game_type.as_str()),
    )
}

fn race_mode(info: &[i32], game_type: &str) -> bool {
    // GameInfoEx v1 replaces game type sniffing. F-DDRace implies DDRace since v6.
    if let &[flags, version, ..] = info
        && version >= 1
    {
        const FNG_DDRACE_DDNET_BW: i32 = (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6);
        return flags & FNG_DDRACE_DDNET_BW != 0
            || (version >= 6 && info.get(2).is_some_and(|flags2| flags2 & (1 << 2) != 0));
    }
    let mode = game_type.to_ascii_lowercase();
    mode.contains("ddrace")
        || mode.contains("mkrace")
        || mode.contains("fng")
        || mode == "bw"
        || game_type.starts_with("bw  ")
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Levels {
    pub master: u8,
    pub game: u8,
    pub chat: u8,
    pub music: u8,
    pub ambient: u8,
}
impl Default for Levels {
    fn default() -> Self {
        Self {
            master: 30,
            game: 30,
            chat: 30,
            music: 30,
            ambient: 30,
        }
    }
}
impl Levels {
    // All gains change together at the next audio callback, even when
    // the sound event queue is full. Muting keeps the user's slider values.
    fn packed(self, muted: bool) -> u32 {
        u32::from_le_bytes([
            if muted { 0 } else { self.master },
            self.game,
            self.chat,
            self.music,
        ])
    }
    fn gains(word: u32) -> [f32; 4] {
        word.to_le_bytes().map(|n| f32::from(n.min(100)) / 100.)
    }
}

#[derive(Default)]
struct Settings {
    failing: AtomicBool,
    levels: AtomicU32,
    pending: std::sync::Mutex<Option<Ambient>>,
    listener: [AtomicU32; 2],
}

#[derive(Clone, Copy)]
struct Voice {
    id: usize,
    sample: &'static [u8],
    offset: f32,
    source: Option<Vec2>,
    balance: [f32; 2],
}
impl Voice {
    fn new(event: SoundEvent) -> Self {
        Self {
            id: event.id as usize,
            sample: if event.id == MENU as i32 {
                MUSIC
            } else {
                AUDIO[event.id as usize].1
            },
            offset: 0.,
            source: event.position.map(|p| Vec2::from(p.map(|n| n as f32))),
            balance: [1.; 2],
        }
    }
    fn locate(&mut self, listener: Vec2) {
        let Some(source) = self.source else {
            return;
        };
        self.balance = world_balance(source, listener);
    }
}

pub(super) fn world_balance(source: Vec2, listener: Vec2) -> [f32; 2] {
    // DDNet's circular field with zero inner radius and a panned world channel.
    let delta = (source - listener) / 1500.;
    let gain = 0.9 * (1. - delta.length()).max(0.).powi(2);
    let pan = delta.x.clamp(-1., 1.);
    [gain * (1. - pan.max(0.)), gain * (1. + pan.min(0.))]
}

// Keep a separate last choice per sound set. Never repeat the preceding
// variant when there is another one, just like CSounds::GetSampleId.
struct Variants {
    last: [Option<usize>; 40],
    state: u32,
}
impl Variants {
    fn new() -> Self {
        Self {
            last: [None; 40],
            state: 0x9e3779b9,
        }
    }
    fn voice(&mut self, event: SoundEvent) -> Voice {
        let mut v = Voice::new(event);
        let set = SOUND_SETS[v.id];
        if set.len() > 1 {
            self.state ^= self.state << 13;
            self.state ^= self.state >> 17;
            self.state ^= self.state << 5;
            let index = match self.last[v.id] {
                Some(prev) => (prev + 1 + self.state as usize % (set.len() - 1)) % set.len(),
                None => self.state as usize % set.len(),
            };
            self.last[v.id] = Some(index);
            v.sample = set[index];
        }
        v
    }
}
pub struct Audio {
    _stream: Stream,
    errors: Receiver<cpal::StreamError>,
    queue: SyncSender<SoundEvent>,
    settings: Arc<Settings>,
}

#[derive(Default)]
struct Recovery {
    failed_since: Option<Instant>,
    healthy_since: Option<Instant>,
    retry_at: Option<Instant>,
    attempts: u32,
    last_warning: Option<Instant>,
}

impl Recovery {
    fn restart(&mut self, now: Instant, failing: bool) -> bool {
        if !failing {
            self.failed_since = None;
            if now.duration_since(*self.healthy_since.get_or_insert(now)) >= Duration::from_secs(10)
            {
                self.attempts = 0;
            }
            return false;
        }
        self.healthy_since = None;
        if now.duration_since(*self.failed_since.get_or_insert(now)) < Duration::from_millis(250) {
            return false;
        }
        self.schedule(now);
        true
    }

    fn schedule(&mut self, now: Instant) {
        self.failed_since = None;
        self.healthy_since = None;
        self.retry_at = Some(now + Duration::from_secs(1 << self.attempts));
        self.attempts = (self.attempts + 1).min(5);
    }

    fn retry_due(&self, now: Instant) -> bool {
        self.retry_at.is_some_and(|at| now >= at)
    }

    fn warn(&mut self, now: Instant, err: impl std::fmt::Display) {
        if self
            .last_warning
            .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(60))
        {
            eprintln!("Audio: {err}");
            self.last_warning = Some(now);
        }
    }
}

#[derive(Default)]
pub(super) struct Output {
    audio: Option<Audio>,
    recovery: Recovery,
}

// PCM is already decoded and linked into the executable. Fault its pages in
// before the mixer needs them, without ever blocking playback on a worker.
fn prepare_samples(threaded: bool) {
    let warm = || {
        for sample in SOUND_SETS.iter().flat_map(|set| set.iter()) {
            for page in sample.chunks(4096) {
                std::hint::black_box(page[0]);
            }
            std::hint::black_box(sample.last().copied());
        }
    };
    if !threaded
        || std::thread::Builder::new()
            .name("game-sounds".into())
            .spawn(warm)
            .is_err()
    {
        warm();
    }
}

impl Output {
    pub(super) fn as_ref(&self) -> Option<&Audio> {
        self.audio.as_ref()
    }

    pub(super) fn update(&mut self, now: Instant, rate: u32, buffer: u32, threaded: bool) {
        if self.audio.is_none() && self.recovery.retry_at.is_none() {
            prepare_samples(threaded);
        }
        if let Some(audio) = &self.audio {
            if let Ok(err) = audio.errors.try_recv() {
                self.recovery.warn(now, err);
            }
            if self
                .recovery
                .restart(now, audio.settings.failing.load(Ordering::Relaxed))
            {
                // CPAL joins its worker on drop. Never drop from the callback itself.
                self.audio = None;
            }
        } else if self.recovery.retry_at.is_none() || self.recovery.retry_due(now) {
            match Audio::open(rate, buffer, self.recovery.attempts == 0) {
                Ok(audio) => {
                    self.audio = Some(audio);
                    self.recovery.retry_at = None;
                }
                Err(err) => {
                    self.recovery.warn(now, err);
                    self.recovery.schedule(now);
                }
            }
        }
    }
}
impl Audio {
    fn open(rate: u32, buffer: u32, verbose: bool) -> Result<Self> {
        let device = cpal::default_host()
            .default_output_device()
            .context("no audio output")?;
        let default = device.default_output_config()?;
        let requested = device
            .supported_output_configs()
            .ok()
            .and_then(|mut configs| {
                configs.find_map(|c| {
                    if c.channels() == default.channels()
                        && c.sample_format() == default.sample_format()
                    {
                        c.try_with_sample_rate(cpal::SampleRate(rate))
                    } else {
                        None
                    }
                })
            });
        let chosen = requested.as_ref().unwrap_or(&default);
        let mut config = chosen.config();
        if verbose && config.sample_rate.0 != rate {
            eprintln!(
                "Audio: {rate} Hz unavailable, using {} Hz",
                config.sample_rate.0
            );
        }
        let size = match *chosen.buffer_size() {
            cpal::SupportedBufferSize::Range { min, max } => buffer.clamp(min, max),
            cpal::SupportedBufferSize::Unknown => buffer,
        };
        config.buffer_size = cpal::BufferSize::Fixed(size);
        let format = chosen.sample_format();
        Self::start(&device, format, &config)
            .or_else(|e| {
                if verbose {
                    eprintln!("Audio: {size}-frame buffer unavailable ({e}), using system buffer");
                }
                config.buffer_size = cpal::BufferSize::Default;
                Self::start(&device, format, &config)
            })
            .or_else(|e| {
                if config.sample_rate == default.sample_rate() {
                    return Err(e);
                }
                if verbose {
                    eprintln!("Audio: cannot open requested stream ({e}), using device defaults");
                }
                Self::start(&device, default.sample_format(), &default.config())
            })
    }

    fn start(device: &cpal::Device, format: SampleFormat, config: &StreamConfig) -> Result<Self> {
        let (queue, rx) = sync_channel(64);
        let (tx, errors) = sync_channel(1);
        let settings = Arc::new(Settings::default());
        let stream = match format {
            SampleFormat::F32 => stream::<f32>(device, config, rx, settings.clone(), tx)?,
            SampleFormat::I16 => stream::<i16>(device, config, rx, settings.clone(), tx)?,
            SampleFormat::U16 => stream::<u16>(device, config, rx, settings.clone(), tx)?,
            _ => bail!("unsupported audio output format"),
        };
        stream.play()?;
        Ok(Self {
            _stream: stream,
            errors,
            queue,
            settings,
        })
    }
    pub fn set_levels(&self, mut levels: Levels, muted: bool, menu: bool) {
        if !menu {
            levels.music = 0;
        }
        if menu || muted || levels.ambient == 0 {
            self.set_ambient(Ambient::default())
        }
        self.settings
            .levels
            .store(levels.packed(muted), Ordering::Relaxed);
    }
    pub fn set_ambient(&self, mix: Ambient) {
        if let Ok(mut pending) = self.settings.pending.lock() {
            *pending = Some(mix)
        }
    }
    pub fn set_listener(&self, center: Vec2) {
        for (axis, value) in self.settings.listener.iter().zip(center.to_array()) {
            axis.store(value.to_bits(), Ordering::Relaxed);
        }
    }
    pub fn play(&self, event: SoundEvent) {
        if (0..AUDIO.len() as i32).contains(&event.id) {
            let _ = self.queue.try_send(event);
        }
    }
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    rx: Receiver<SoundEvent>,
    settings: Arc<Settings>,
    errors: SyncSender<cpal::StreamError>,
) -> Result<Stream> {
    let status = settings.clone();
    let channels = config.channels as usize;
    let rate = 24000. / config.sample_rate.0 as f32;
    let mut voices = Vec::<Voice>::with_capacity(25);
    let mut variants = Variants::new();
    let mut current = [0.; 4];
    let mut ambient = Ambient::default();
    Ok(device.build_output_stream(
        config,
        move |output: &mut [T], _| {
            settings.failing.store(false, Ordering::Relaxed);
            while let Ok(event) = rx.try_recv() {
                if voices.len() < 24 {
                    voices.push(variants.voice(event));
                }
            }
            let target = Levels::gains(settings.levels.load(Ordering::Relaxed));
            if target[0] > 0. && target[3] > 0. && !voices.iter().any(|v| v.id == MENU) {
                voices.push(Voice::new(SoundEvent::global(MENU as i32)));
            }
            let listener = Vec2::from(
                settings
                    .listener
                    .each_ref()
                    .map(|axis| f32::from_bits(axis.load(Ordering::Relaxed))),
            );
            for v in &mut voices {
                v.locate(listener);
            }
            if let Ok(mut slot) = settings.pending.try_lock()
                && let Some(next) = slot.take()
            {
                ambient.sync(next)
            }
            mix(
                output,
                channels,
                rate,
                &mut voices,
                &mut current,
                target,
                &mut ambient,
            );
        },
        move |err| {
            if !status.failing.swap(true, Ordering::Relaxed) {
                let _ = errors.try_send(err);
            } else if cfg!(target_os = "linux") {
                // CPAL 0.16 immediately polls again on ALSA POLLERR.
                std::thread::sleep(Duration::from_millis(5));
            }
        },
        None,
    )?)
}

fn mix<T: SizedSample + FromSample<f32>>(
    output: &mut [T],
    channels: usize,
    rate: f32,
    voices: &mut Vec<Voice>,
    current: &mut [f32; 4],
    target: [f32; 4],
    ambient: &mut Ambient,
) {
    // Smooth slider movements over at most 5 ms. Stop muted voices outright
    // so old effects never reappear after unmuting.
    if target[0] == 0. {
        voices.clear();
        *current = target;
        output.fill(T::from_sample(0.));
        return;
    }
    let step = rate / 120.;
    for frame in output.chunks_exact_mut(channels) {
        for (now, goal) in current.iter_mut().zip(target) {
            *now += (goal - *now).clamp(-step, step);
        }
        let mut bus = [[0_f32; 2]; 3];
        voices.retain_mut(|v| {
            let channel = match v.id {
                MENU => 2,
                32..=34 => 1,
                _ => 0,
            };
            if target[channel + 1] == 0. {
                return false;
            }
            let sample = v.sample;
            let stereo = v.id == MENU;
            let stride = if stereo { 4 } else { 2 };
            let frames = sample.len() / stride;
            if v.offset as usize >= frames {
                if !stereo {
                    return false;
                }
                v.offset %= frames as f32;
            }
            let offset = v.offset as usize * stride;
            for (i, (side, gain)) in bus[channel].iter_mut().zip(v.balance).enumerate() {
                let k = offset + if stereo { 2 * i } else { 0 };
                let value = i16::from_le_bytes([sample[k], sample[k + 1]]) as f32 / 65536.;
                *side += value * gain;
            }
            v.offset += rate;
            true
        });
        let map = ambient.frame(rate);
        let [master, game, chat, music] = *current;
        let stereo = [0, 1].map(|i| {
            let mixed = bus[0][i].clamp(-1., 1.) * game
                + bus[1][i].clamp(-1., 1.) * chat
                + bus[2][i] * music
                + map[i];
            mixed.clamp(-1., 1.) * master
        });
        if channels == 1 {
            frame[0] = T::from_sample((stereo[0] + stereo[1]) * 0.5);
        } else {
            frame[0] = T::from_sample(stereo[0]);
            frame[1] = T::from_sample(stereo[1]);
            frame[2..].fill(T::from_sample(0.));
        }
    }
}

/// One 20 ms block of stereo audio per simulation tick, without a sound device.
pub(super) struct OfflineMixer {
    voices: Vec<Voice>,
    variants: Variants,
    gains: [f32; 4],
}
impl OfflineMixer {
    pub fn new(mut levels: Levels, muted: bool) -> Self {
        levels.music = 0;
        Self {
            voices: Vec::with_capacity(24),
            variants: Variants::new(),
            gains: Levels::gains(levels.packed(muted)),
        }
    }
    pub fn tick(
        &mut self,
        listener: Vec2,
        events: impl Iterator<Item = SoundEvent>,
        ambient: Ambient,
    ) -> [i16; 1920] {
        let mut samples = [0; 1920];
        self.render(listener, events, ambient, &mut samples);
        samples
    }
    pub fn render(
        &mut self,
        listener: Vec2,
        events: impl Iterator<Item = SoundEvent>,
        mut ambient: Ambient,
        samples: &mut [i16],
    ) {
        for event in events {
            if self.voices.len() < 24 && (0..AUDIO.len() as i32).contains(&event.id) {
                self.voices.push(self.variants.voice(event));
            }
        }
        for v in &mut self.voices {
            v.locate(listener);
        }
        let target = self.gains;
        mix(
            samples,
            2,
            0.5,
            &mut self.voices,
            &mut self.gains,
            target,
            &mut ambient,
        );
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn race_sound_flags_override_legacy_game_type() {
        for bit in 0..=7 {
            assert_eq!(race_mode(&[1 << bit, 1], "DDRace"), (3..=6).contains(&bit));
        }
        assert!(race_mode(&[0, 6, 4], "DM"));
        assert!(!race_mode(&[0, 5, 4], "DM"));
        assert!(!race_mode(&[0, 6], "DDRace"));
        for name in ["DDRaceNetwork", "mkRace", "iFNG", "BW", "bw  test"] {
            assert!(race_mode(&[0, 0], name));
        }
        for name in ["DM", "Race", "FastCap", "DDNet", "BW  test", ""] {
            assert!(!race_mode(&[16], name));
        }
    }

    #[test]
    fn first_world_sound_and_offline_filter_survive_both_loading_modes() {
        let options = crate::desktop::settings::Options {
            snd_gun: 0,
            snd_long_pain: 0,
            ..Default::default()
        };
        for threaded in [false, true] {
            prepare_samples(threaded);
            for id in [0, 12] {
                let event = SoundEvent {
                    id,
                    position: Some([0, 0]),
                };
                for game in ["DM", "DDRace"] {
                    let mut mixer = OfflineMixer::new(Levels::default(), false);
                    let samples = mixer.tick(
                        Vec2::ZERO,
                        std::iter::once(event).filter(|e| options.sound(e, race_mode(&[], game))),
                        Ambient::default(),
                    );
                    assert_eq!(samples.iter().any(|&v| v != 0), game == "DM");
                }
            }
        }
    }

    #[test]
    fn persistent_output_failure_backs_off_until_playback_recovers() {
        let t = Instant::now();
        let mut recovery = Recovery::default();
        assert!(!recovery.restart(t, true));
        assert!(!recovery.restart(t + Duration::from_millis(100), false));
        assert!(!recovery.restart(t + Duration::from_secs(1), true));
        assert!(recovery.restart(t + Duration::from_secs(2), true));
        assert!(!recovery.retry_due(t + Duration::from_secs(2)));
        assert!(recovery.retry_due(t + Duration::from_secs(3)));
        recovery.schedule(t + Duration::from_secs(3));
        assert!(!recovery.retry_due(t + Duration::from_secs(4)));
        assert!(recovery.retry_due(t + Duration::from_secs(5)));
        assert!(!recovery.restart(t + Duration::from_secs(5), false));
        assert!(!recovery.restart(t + Duration::from_secs(16), false));
        recovery.schedule(t + Duration::from_secs(16));
        assert!(recovery.retry_due(t + Duration::from_secs(17)));
    }
    fn render(id: i32, gains: [f32; 4]) -> Vec<f32> {
        let mut out = vec![0.; AUDIO[id as usize].1.len()];
        let mut voices = vec![Voice::new(SoundEvent::global(id))];
        mix(
            &mut out,
            2,
            1.,
            &mut voices,
            &mut gains.clone(),
            gains,
            &mut Ambient::default(),
        );
        out
    }

    #[test]
    fn separate_channels_and_master_gain() {
        for id in [0, 31, 32, 33, 34, 35] {
            let chat = (32..=34).contains(&id);
            let full = render(id, [1.; 4]);
            let level = if chat {
                [0.5, 0., 0.5, 0.]
            } else {
                [0.5, 0.5, 0., 0.]
            };
            let quarter = render(id, level);
            let muted = render(id, [1., level[2], level[1], 0.]);
            assert!(full.iter().any(|&v| v != 0.));
            assert!(
                full.iter()
                    .zip(quarter)
                    .all(|(&v, reduced)| reduced == v * 0.25)
            );
            assert!(muted.iter().all(|&v| v == 0.));
        }
    }

    #[test]
    fn mute_stops_existing_voices_and_leaves_settings_intact() {
        let levels = Levels {
            master: 20,
            game: 75,
            chat: 50,
            music: 25,
            ambient: 30,
        };
        let on = Levels::gains(levels.packed(false));
        let off = Levels::gains(levels.packed(true));
        assert_eq!(on, [0.2, 0.75, 0.5, 0.25]);
        let mut voices = vec![Voice::new(SoundEvent::global(0)); 24];
        let mut current = [1.; 4];
        let mut out = [0f32; 1024];
        mix(
            &mut out,
            2,
            0.5,
            &mut voices,
            &mut current,
            on,
            &mut Ambient::default(),
        );
        assert_eq!(current, on);
        assert!(!voices.is_empty());
        assert!(out[480..].iter().all(|&v| v.abs() <= 0.2));
        let mut samples = [0u16; 64];
        mix(
            &mut samples,
            1,
            1.,
            &mut voices,
            &mut current,
            off,
            &mut Ambient::default(),
        );
        assert!(samples.iter().all(|&v| v == 32768));
        assert!(voices.is_empty());
        mix(
            &mut out,
            2,
            0.5,
            &mut voices,
            &mut current,
            on,
            &mut Ambient::default(),
        );
        assert!(out.iter().all(|&v| v == 0.));
    }

    #[test]
    fn listener_movement_changes_pan_and_distance() {
        let mut voice = Voice::new(SoundEvent {
            id: 0,
            position: Some([750, 0]),
        });
        voice.locate(Vec2::ZERO);
        assert_eq!(voice.balance, [0.1125, 0.225]);
        let mut out = [0f32; 4096];
        mix(
            &mut out,
            2,
            1.,
            &mut vec![voice],
            &mut [1.; 4],
            [1.; 4],
            &mut Ambient::default(),
        );
        assert!(out.iter().any(|&v| v != 0.));
        assert!(out.as_chunks::<2>().0.iter().all(|s| s[0] * 2. == s[1]));
        voice.locate(Vec2::new(1500., 0.));
        assert_eq!(voice.balance, [0.225, 0.1125]);
        voice.locate(Vec2::new(750., 0.));
        assert_eq!(voice.balance, [0.9, 0.9]);
        voice.locate(Vec2::new(750., 1500.));
        assert_eq!(voice.balance, [0., 0.]);
        let mut chat = Voice::new(SoundEvent::global(33));
        chat.locate(Vec2::splat(9000.));
        assert_eq!(chat.balance, [1., 1.]);
    }

    #[test]
    fn variants_do_not_repeat_and_menu_loops_in_stereo() {
        let mut variants = Variants::new();
        assert_eq!(SOUND_SETS.iter().map(|s| s.len()).sum::<usize>(), 115);
        for (i, set) in SOUND_SETS.iter().enumerate() {
            for s in *set {
                assert!(!s.is_empty() && s.len().is_multiple_of(2));
            }
            let mut last = None;
            for _ in 0..30 {
                let v = variants.voice(SoundEvent::global(i as i32));
                if set.len() > 1 {
                    assert_ne!(last, Some(v.sample.as_ptr()));
                }
                last = Some(v.sample.as_ptr());
            }
        }
        let mut v = Voice::new(SoundEvent::global(MENU as i32));
        v.offset = (MUSIC.len() / 4 - 20) as f32;
        let mut voices = vec![v];
        let mut out = vec![0f32; 48000];
        let mut levels = [1., 0., 0., 0.4];
        mix(
            &mut out,
            2,
            1.,
            &mut voices,
            &mut levels,
            [1., 0., 0., 0.4],
            &mut Ambient::default(),
        );
        assert_eq!(voices[0].offset, 23980.);
        assert!(out.as_chunks::<2>().0.iter().any(|pair| pair[0] != pair[1]));
        mix(
            &mut out,
            2,
            1.,
            &mut voices,
            &mut levels,
            [1., 0., 0., 0.],
            &mut Ambient::default(),
        );
        assert!(voices.is_empty() && out.iter().all(|x| *x == 0.));
    }
    #[test]
    fn all_effects_mix_and_stop() {
        assert_eq!(AUDIO.len(), 40);
        for (i, (name, bytes)) in AUDIO.iter().enumerate() {
            assert_eq!(name.parse::<usize>().unwrap(), i);
            assert!(bytes.len().is_multiple_of(2));
            let mut voices = vec![Voice::new(SoundEvent::global(i as i32)); 3];
            let mut out = vec![0f32; bytes.len() * 2 + 2];
            mix(
                &mut out,
                2,
                0.5,
                &mut voices,
                &mut [1.; 4],
                [1.; 4],
                &mut Ambient::default(),
            );
            assert!(out.iter().any(|v| *v != 0.));
            assert!(
                out.as_chunks::<2>()
                    .0
                    .iter()
                    .all(|p| p[0] == p[1] && p[0].abs() <= 1.)
            );
            assert!(voices.is_empty());
            assert_eq!(out.last(), Some(&0.));
        }
    }
}
