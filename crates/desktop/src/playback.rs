//! Local audio preview: which clip is playing, and the sound output that plays it.
//!
//! Decoding runs in the background, so its result can arrive after the person pressed Stop or chose
//! another clip. Each request has a number, and only the newest one may start a sound.
use photo_media::audio::{Decoder, stereo_mix};
use rodio::{ChannelCount, SampleRate, Source, mixer::Mixer};
use std::{
    num::NonZero,
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// The preview plays at most this much of a clip.
const MAX_SECONDS: usize = 120;
/// Most decoded sound kept in memory: 64 Mi samples of 4 bytes, so 256 MiB. Two minutes of 5.1
/// sound at 48 kHz need about half of this.
const MAX_SAMPLES: usize = 64 << 20;
/// A sound card still plays what it has received for a moment after the clip has ended.
const TAIL: Duration = Duration::from_millis(500);
/// A card that stops asking for sound, for example because it was unplugged, never reaches the
/// end of the clip. Playback then ends this long after the clip should have.
const LATE: Duration = Duration::from_secs(5);

/// Decoded sound, kept in memory while it plays.
#[derive(Clone)]
pub struct Pcm {
    pub samples: Arc<Vec<f32>>,
    pub channels: u16,
    pub rate: u32,
    /// See `StreamInfo::channel_mask`.
    pub mask: u32,
}
impl std::fmt::Debug for Pcm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Pcm({} samples)", self.samples.len())
    }
}
impl Pcm {
    fn seconds(&self) -> f64 {
        let frames = self.samples.len() / usize::from(self.channels).max(1);
        frames as f64 / f64::from(self.rate.max(1))
    }
    /// What the person hears of a long clip.
    pub fn part(&self) -> String {
        let (channels, rate) = (usize::from(self.channels), self.rate as usize);
        let limit = max_samples(channels, rate, MAX_SAMPLES);
        if limit < rate * channels * MAX_SECONDS && self.samples.len() >= limit {
            format!("first {:.0} seconds, to limit memory use", self.seconds())
        } else {
            "first 2 minutes".into()
        }
    }
}

/// Longest preview in samples: whole frames, two minutes, and no more than `memory` samples.
fn max_samples(channels: usize, rate: usize, memory: usize) -> usize {
    (rate * MAX_SECONDS).min(memory / channels.max(1)) * channels
}

/// Decodes the start of a file. Stops early when `wanted` says that nobody waits for it any more,
/// so that choosing clips quickly does not fill the memory with sound that is never played.
pub fn decode(path: &Path, wanted: impl Fn() -> bool) -> anyhow::Result<Pcm> {
    decode_part(Decoder::open(path)?, wanted, MAX_SAMPLES)
}
fn decode_part(mut d: Decoder, wanted: impl Fn() -> bool, memory: usize) -> anyhow::Result<Pcm> {
    let (channels, rate) = (d.info.channels, d.info.sample_rate);
    let limit = max_samples(channels, rate as usize, memory);
    let mut samples: Vec<f32> = Vec::new();
    while samples.len() < limit {
        anyhow::ensure!(wanted(), "Another clip was chosen");
        let Some(mut block) = d.next_block()? else {
            break;
        };
        block.truncate(limit - samples.len());
        let need = samples.len() + block.len();
        if need > samples.capacity() {
            // Grow like a normal vector, but never past the limit.
            let size = need.max(samples.capacity() * 2).min(limit);
            samples
                .try_reserve_exact(size - samples.len())
                .map_err(|_| anyhow::anyhow!("Not enough memory to play this file"))?;
        }
        samples.extend(block);
    }
    Ok(Pcm {
        samples: Arc::new(samples),
        channels: channels as u16,
        rate,
        mask: d.info.channel_mask,
    })
}

/// Somewhere to play sound. The application uses a real device; tests read the mixed samples instead.
pub trait Output {
    fn mixer(&self) -> &Mixer;
    fn channels(&self) -> u16;
}
impl Output for rodio::MixerDeviceSink {
    fn mixer(&self) -> &Mixer {
        self.mixer()
    }
    fn channels(&self) -> u16 {
        self.config().channel_count().get()
    }
}

/// How to play a clip on an output with another number of channels: for each channel to play, the
/// share of every channel of the clip. `None` plays the channels as they are.
///
/// rodio itself only keeps the first channels, which drops the centre of a surround film, where the
/// speech is, and the right side of a stereo clip on a single speaker.
fn downmix(pcm: &Pcm, output: u16) -> Option<Vec<Vec<f32>>> {
    let n = pcm.channels;
    // Channels can only go out one to one when both sides agree on what each of them is.
    let standard = u64::from(pcm.mask) == (1 << n) - 1 || pcm.mask.count_ones() != u32::from(n);
    if n == 1 || n == output || n < output && (n == 2 || standard) {
        return None;
    }
    let mix = stereo_mix(n.into(), if n == 2 { 0 } else { pcm.mask });
    Some(if output == 1 {
        vec![mix.iter().map(|[l, r]| (l + r) / 2.).collect()]
    } else {
        (0..2)
            .map(|side| mix.iter().map(|w| w[side]).collect())
            .collect()
    })
}

/// One decoded clip as a single unbroken span.
///
/// rodio's own `SamplesBuffer` is converted in pieces of 32,768 samples, and its `Player` starts with
/// a short silence in another format. Both lose the channel order of a clip whose channel count does
/// not divide those pieces, such as 5.1 sound, so this application uses neither.
struct Clip {
    pcm: Pcm,
    mix: Option<Vec<Vec<f32>>>,
    frame: usize,
    channel: usize,
    channels: ChannelCount,
    rate: SampleRate,
    gain: f32,
    ended: Arc<AtomicBool>,
}
impl Iterator for Clip {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let width = usize::from(self.pcm.channels);
        let start = self.frame * width;
        let Some(frame) = self.pcm.samples.get(start..start + width) else {
            self.ended.store(true, Ordering::Relaxed);
            return None;
        };
        let s = match &self.mix {
            None => frame[self.channel],
            Some(mix) => frame
                .iter()
                .zip(&mix[self.channel])
                .map(|(s, w)| s * w)
                .sum(),
        };
        self.channel += 1;
        if self.channel == usize::from(self.channels.get()) {
            self.channel = 0;
            self.frame += 1;
        }
        Some(s * self.gain)
    }
}
impl Source for Clip {
    fn current_span_len(&self) -> Option<usize> {
        None // the format never changes
    }
    fn channels(&self) -> ChannelCount {
        self.channels
    }
    fn sample_rate(&self) -> SampleRate {
        self.rate
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
}

/// An open output with a clip on it. Closing it stops the sound.
struct Sound<D> {
    _device: D,
    ended: Arc<AtomicBool>,
    close_at: Instant,
    ending: bool,
}

pub struct Playback<D: Output = rodio::MixerDeviceSink> {
    /// Media index, and whether it is the processed version.
    playing: Option<(usize, bool)>,
    request: Arc<AtomicU64>,
    sound: Option<Sound<D>>,
}
impl<D: Output> Default for Playback<D> {
    fn default() -> Self {
        Self {
            playing: None,
            request: Arc::default(),
            sound: None,
        }
    }
}

pub fn open_default_device() -> Result<rodio::MixerDeviceSink, String> {
    let mut device = rodio::DeviceSinkBuilder::open_default_sink()
        .map_err(|e| format!("No audio output device: {e}"))?;
    device.log_on_drop(false);
    Ok(device)
}

impl<D: Output> Playback<D> {
    pub fn playing(&self) -> Option<(usize, bool)> {
        self.playing
    }
    /// Whether [`Self::poll`] has something to watch.
    pub fn sounding(&self) -> bool {
        self.sound.is_some()
    }
    /// Selects a clip and silences the previous one at once. Returns the request number to pass to
    /// [`Self::ready`] once the clip is decoded.
    pub fn request(&mut self, clip: (usize, bool)) -> u64 {
        self.stop();
        self.playing = Some(clip);
        self.request.load(Ordering::Relaxed)
    }
    /// For the decoder: whether this request is still the newest one.
    pub fn wanted(&self, request: u64) -> impl Fn() -> bool + Send + 'static {
        let newest = self.request.clone();
        move || newest.load(Ordering::Relaxed) == request
    }
    /// Starts a decoded clip. Returns `None` if the person has since stopped it or chosen another.
    ///
    /// The output is opened for each clip, so playback recovers after a device is unplugged and
    /// follows a change of the system's default device.
    pub fn ready(
        &mut self,
        request: u64,
        pcm: Result<Pcm, String>,
        gain: f32,
        open: impl FnOnce() -> Result<D, String>,
    ) -> Option<Result<(), String>> {
        if request != self.request.load(Ordering::Relaxed) {
            return None;
        }
        self.sound = None;
        let started = pcm.and_then(|pcm| {
            let (Some(channels), Some(rate)) = (NonZero::new(pcm.channels), NonZero::new(pcm.rate))
            else {
                return Err("Playback failed: invalid channel count or sample rate".into());
            };
            let device = open()?;
            let mix = downmix(&pcm, device.channels());
            let channels = match &mix {
                None => channels,
                Some(m) => NonZero::new(m.len() as u16).unwrap_or(channels),
            };
            let ended = Arc::new(AtomicBool::new(false));
            let close_at = Instant::now() + Duration::from_secs_f64(pcm.seconds()) + LATE;
            device.mixer().add(Clip {
                pcm,
                mix,
                frame: 0,
                channel: 0,
                channels,
                rate,
                gain,
                ended: ended.clone(),
            });
            self.sound = Some(Sound {
                _device: device,
                ended,
                close_at,
                ending: false,
            });
            Ok(())
        });
        if started.is_err() {
            self.playing = None;
        }
        Some(started)
    }
    /// Call this regularly while a clip plays. Once the clip has ended, it is no longer shown as
    /// playing, and the output and the decoded sound are released.
    pub fn poll(&mut self, now: Instant) {
        let Some(s) = &mut self.sound else { return };
        if !s.ending && s.ended.load(Ordering::Relaxed) {
            s.ending = true;
            s.close_at = s.close_at.min(now + TAIL);
        }
        if now >= s.close_at {
            self.stop();
        }
    }
    pub fn stop(&mut self) {
        self.request.fetch_add(1, Ordering::Relaxed);
        self.playing = None;
        self.sound = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::mixer::{MixerSource, mixer};
    use std::{cell::RefCell, rc::Rc};

    const A: (usize, bool) = (0, false);
    const B: (usize, bool) = (0, true);

    /// A pretend sound card. `Heard` is what it plays; like a real one, it is silent once closed.
    struct Card(Mixer, u16, Arc<AtomicBool>);
    impl Output for Card {
        fn mixer(&self) -> &Mixer {
            &self.0
        }
        fn channels(&self) -> u16 {
            self.1
        }
    }
    impl Drop for Card {
        fn drop(&mut self) {
            self.2.store(true, Ordering::Relaxed);
        }
    }
    struct Heard(MixerSource, Arc<AtomicBool>);
    impl Iterator for Heard {
        type Item = f32;
        fn next(&mut self) -> Option<f32> {
            if self.1.load(Ordering::Relaxed) {
                return Some(0.);
            }
            Some(self.0.next().unwrap_or(0.))
        }
    }
    fn card(channels: u16, rate: u32) -> (Card, Heard) {
        let (m, heard) = mixer(NonZero::new(channels).unwrap(), NonZero::new(rate).unwrap());
        let closed = Arc::new(AtomicBool::new(false));
        (Card(m, channels, closed.clone()), Heard(heard, closed))
    }
    fn pcm(samples: Arc<Vec<f32>>, channels: u16, rate: u32) -> Pcm {
        Pcm {
            samples,
            channels,
            rate,
            mask: 0,
        }
    }
    fn unused() -> Result<Card, String> {
        panic!("the output must not be opened")
    }
    fn tone(channels: u16, rate: u32, hz: f32, seconds: f32) -> Pcm {
        let frames = (rate as f32 * seconds).round() as usize;
        let mut v = Vec::with_capacity(frames * channels as usize);
        for i in 0..frames {
            let s = 0.5 * (std::f32::consts::TAU * hz * i as f32 / rate as f32).sin();
            v.extend(std::iter::repeat_n(s, channels as usize));
        }
        pcm(Arc::new(v), channels, rate)
    }
    /// Plays one clip on a pretend card and returns everything heard, up to `seconds`.
    fn play(clip: Pcm, gain: f32, out_channels: u16, out_rate: u32, seconds: f32) -> Vec<f32> {
        let (c, heard) = card(out_channels, out_rate);
        let mut p = Playback::default();
        let id = p.request(A);
        assert_eq!(p.ready(id, Ok(clip), gain, || Ok(c)), Some(Ok(())));
        assert_eq!(p.playing(), Some(A));
        heard
            .take((out_rate as f32 * seconds) as usize * out_channels as usize)
            .collect()
    }
    fn peak(v: &[f32]) -> f32 {
        v.iter().fold(0., |m, s| m.max(s.abs()))
    }
    /// Seconds from the start to the last audible sample.
    fn length(v: &[f32], channels: u16, rate: u32) -> f32 {
        let last = v.iter().rposition(|s| s.abs() > 0.01).map_or(0, |i| i + 1);
        last as f32 / f32::from(channels) / rate as f32
    }
    /// Pitch of the first channel, counted from upward zero crossings in the middle of the sound.
    fn pitch(v: &[f32], channels: u16, rate: u32, seconds: f32) -> f32 {
        let one: Vec<f32> = v.iter().step_by(channels as usize).copied().collect();
        let part =
            &one[(rate as f32 * seconds * 0.2) as usize..(rate as f32 * seconds * 0.8) as usize];
        let ups = part.windows(2).filter(|w| w[0] < 0. && w[1] >= 0.).count();
        ups as f32 / (seconds * 0.6)
    }

    #[test]
    fn unusual_sample_rates_keep_length_pitch_and_level() {
        for out_rate in [44_100, 48_000, 192_000] {
            for rate in [
                8_000, 11_025, 12_345, 22_050, 44_099, 44_100, 48_000, 88_200, 96_000, 176_400,
                192_000, 384_000, 768_000,
            ] {
                let heard = play(tone(1, rate, 440., 0.5), 1., 1, out_rate, 0.7);
                let (len, hz, top) = (
                    length(&heard, 1, out_rate),
                    pitch(&heard, 1, out_rate, 0.5),
                    peak(&heard),
                );
                let case = format!("{rate} Hz on a {out_rate} Hz output: {len} s, {hz} Hz, {top}");
                assert!((len - 0.5).abs() < 0.002, "{case}");
                assert!((hz - 440.).abs() < 8., "{case}");
                assert!((top - 0.5).abs() < 0.05, "{case}");
                assert!(heard.iter().all(|s| s.is_finite()), "{case}");
            }
        }
    }

    #[test]
    fn extreme_sample_rates_do_not_panic_or_hang() {
        // 1 Hz and 768 kHz are the limits that the decoder accepts.
        for (rate, samples) in [(1, 2), (2, 3), (767_999, 4_000), (768_000, 4_000)] {
            let heard = play(
                pcm(Arc::new(vec![0.25; samples]), 1, rate),
                1.,
                2,
                48_000,
                0.2,
            );
            assert!(
                heard.iter().all(|s| s.is_finite() && s.abs() <= 0.3),
                "{rate} Hz"
            );
            assert!(peak(&heard) > 0.2, "{rate} Hz was silent");
        }
    }

    #[test]
    fn every_channel_count_plays_at_the_right_speed() {
        for channels in 1..=32 {
            for out in [1, 2, 6] {
                let heard = play(tone(channels, 44_100, 440., 0.3), 1., out, 48_000, 0.5);
                let case = format!("{channels} channels on a {out}-channel output");
                let len = length(&heard, out, 48_000);
                assert!((len - 0.3).abs() < 0.002, "{case}: {len} s");
                let hz = pitch(&heard, out, 48_000, 0.3);
                assert!((hz - 440.).abs() < 10., "{case}: {hz} Hz");
            }
        }
    }

    /// Long enough to span rodio's conversion pieces of 32,768 samples.
    #[test]
    fn every_channel_keeps_its_place_for_the_whole_clip() {
        for channels in 1..=8u16 {
            let frame: Vec<f32> = (1..=channels).map(|c| f32::from(c) / 100.).collect();
            for (out, rate) in [(2, 48_000), (6, 48_000), (8, 48_000)] {
                if out < channels {
                    continue; // mixed down, see below
                }
                let clip = pcm(Arc::new(frame.repeat(44_100)), channels, 44_100);
                let heard = play(clip, 1., out, rate, 0.9);
                for (i, s) in heard.iter().enumerate() {
                    let c = i % usize::from(out);
                    let want = match frame.get(c) {
                        Some(w) => *w,
                        None if c == 1 => frame[0], // mono also plays on the right
                        None => 0.,
                    };
                    assert!(
                        (s - want).abs() < 0.002,
                        "{channels} channels, output {c} of {out}, sample {i}: {s}"
                    );
                }
            }
        }
    }

    #[test]
    fn mono_reaches_both_speakers_and_stereo_is_not_swapped() {
        let mono = play(
            pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000),
            1.,
            2,
            48_000,
            0.05,
        );
        assert!((mono[2_000] - 0.4).abs() < 0.01 && (mono[2_001] - 0.4).abs() < 0.01);
        let samples = [0.1, 0.3].repeat(4_800);
        let stereo = play(pcm(Arc::new(samples), 2, 48_000), 1., 2, 48_000, 0.05);
        assert!((stereo[2_000] - 0.1).abs() < 0.01 && (stereo[2_001] - 0.3).abs() < 0.01);
    }

    /// Plays one sound in one channel of a surround clip and returns what each speaker gives.
    fn speakers(channels: u16, mask: u32, only: usize, out: u16) -> Vec<f32> {
        let mut frame = vec![0.; channels.into()];
        frame[only] = 0.8;
        let clip = Pcm {
            mask,
            ..pcm(Arc::new(frame.repeat(44_100)), channels, 44_100)
        };
        let heard = play(clip, 1., out, 48_000, 0.9);
        // The same level at the start and at the end: no channel wanders off in a long clip.
        let at = |frame: usize| heard[frame * usize::from(out)..][..out.into()].to_vec();
        for (a, b) in at(2_000).iter().zip(at(42_000)) {
            assert!((a - b).abs() < 0.001, "{channels} channels, only {only}");
        }
        at(2_000)
    }

    #[test]
    fn speech_in_the_centre_is_heard_on_stereo_and_mono_speakers() {
        for (channels, mask) in [
            (3, 0x7),
            (5, 0x37),
            (6, 0x3F),
            (6, 0x60F),
            (6, 0),
            (8, 0x63F),
        ] {
            let s = speakers(channels, mask, 2, 2);
            assert!(
                s[0] > 0.1 && (s[0] - s[1]).abs() < 0.001,
                "{channels}: {s:?}"
            );
            assert!(speakers(channels, mask, 2, 1)[0] > 0.1);
        }
    }

    #[test]
    fn surround_sides_stay_on_their_side_and_bass_effects_are_left_out() {
        for (only, left, right) in [
            (0, true, false),
            (1, false, true),
            (3, false, false),
            (4, true, false),
            (5, false, true),
        ] {
            let s = speakers(6, 0x3F, only, 2);
            assert_eq!(
                (s[0] > 0.1, s[1] > 0.1),
                (left, right),
                "channel {only}: {s:?}"
            );
        }
    }

    #[test]
    fn a_full_surround_mix_does_not_clip() {
        for channels in 3..=32 {
            for out in [1, 2] {
                let clip = pcm(
                    Arc::new(vec![1.; usize::from(channels) * 4_800]),
                    channels,
                    48_000,
                );
                assert!(
                    peak(&play(clip, 1., out, 48_000, 0.05)) <= 1.0001,
                    "{channels}"
                );
            }
        }
    }

    #[test]
    fn both_sides_of_a_stereo_clip_are_heard_on_one_speaker() {
        for only in 0..2 {
            assert!((speakers(2, 0x3, only, 1)[0] - 0.4).abs() < 0.001);
        }
    }

    #[test]
    fn surround_speakers_get_their_own_channels_only_when_the_layouts_match() {
        for only in 0..6 {
            let s = speakers(6, 0x60F, only, 6);
            let loud: Vec<_> = (0..6).filter(|c| s[*c] > 0.1).collect();
            assert_eq!(loud, [only]);
        }
        // 5.0 has no bass channel. Sent as it is, its rear left would come out of the subwoofer.
        let s = speakers(5, 0x37, 3, 6);
        assert!(s[0] > 0.1 && s[3] == 0., "{s:?}");
    }

    #[test]
    fn gain_changes_the_level() {
        for gain in [0.05, 0.5, 1., 1.5] {
            let heard = play(
                pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000),
                gain,
                1,
                48_000,
                0.05,
            );
            assert!((heard[1_000] - 0.4 * gain).abs() < 0.01, "gain {gain}");
        }
    }

    #[test]
    fn an_empty_clip_is_silent() {
        assert_eq!(
            peak(&play(pcm(Arc::new(vec![]), 2, 48_000), 1., 2, 48_000, 0.05)),
            0.
        );
    }

    #[test]
    fn invalid_format_is_refused_without_opening_the_output() {
        for (channels, rate) in [(0, 48_000), (2, 0), (0, 0)] {
            let mut p = Playback::default();
            let id = p.request(A);
            let r = p.ready(
                id,
                Ok(pcm(Arc::new(vec![0.1; 8]), channels, rate)),
                1.,
                unused,
            );
            assert!(r.unwrap().unwrap_err().contains("invalid channel count"));
            assert_eq!(p.playing(), None);
        }
    }

    #[test]
    fn a_missing_device_is_reported_and_the_next_try_can_work() {
        let mut p = Playback::default();
        let id = p.request(A);
        let clip = || Ok(pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000));
        let r = p.ready(
            id,
            clip(),
            1.,
            || Err("No audio output device: none".into()),
        );
        assert_eq!(r, Some(Err("No audio output device: none".into())));
        assert_eq!(p.playing(), None);
        p.stop();
        let (c, heard) = card(1, 48_000);
        let id = p.request(A);
        assert_eq!(p.ready(id, clip(), 1., || Ok(c)), Some(Ok(())));
        assert!(peak(&heard.take(2_000).collect::<Vec<_>>()) > 0.3);
    }

    #[test]
    fn the_output_is_opened_again_for_each_clip_and_released_by_stop() {
        struct Counted(Mixer, Rc<RefCell<(u32, u32)>>);
        impl Output for Counted {
            fn mixer(&self) -> &Mixer {
                &self.0
            }
            fn channels(&self) -> u16 {
                1
            }
        }
        impl Drop for Counted {
            fn drop(&mut self) {
                self.1.borrow_mut().1 += 1;
            }
        }
        let count = Rc::new(RefCell::new((0, 0)));
        let mut p = Playback::default();
        for clip in [A, B] {
            let id = p.request(clip);
            let r = p.ready(id, Ok(tone(1, 48_000, 440., 0.1)), 1., || {
                count.borrow_mut().0 += 1;
                Ok(Counted(
                    mixer(NonZero::new(1).unwrap(), NonZero::new(48_000).unwrap()).0,
                    count.clone(),
                ))
            });
            assert_eq!(r, Some(Ok(())));
        }
        assert_eq!(*count.borrow(), (2, 1));
        p.stop();
        assert_eq!(*count.borrow(), (2, 2));
    }

    #[test]
    fn a_failed_decode_reports_the_reason_and_stops_the_old_clip() {
        let (c, mut heard) = card(1, 48_000);
        let mut p = Playback::default();
        let id = p.request(A);
        p.ready(
            id,
            Ok(pcm(Arc::new(vec![0.4; 48_000]), 1, 48_000)),
            1.,
            || Ok(c),
        );
        assert!(peak(&heard.by_ref().take(1_000).collect::<Vec<_>>()) > 0.3);
        let id = p.request(B);
        assert_eq!(
            p.ready(id, Err("bad file".into()), 1., unused),
            Some(Err("bad file".into()))
        );
        assert_eq!(p.playing(), None);
        heard.by_ref().take(4_800).for_each(drop);
        assert_eq!(peak(&heard.take(1_000).collect::<Vec<_>>()), 0.);
    }

    #[test]
    fn stop_silences_a_clip() {
        let (c, mut heard) = card(1, 48_000);
        let mut p = Playback::default();
        let id = p.request(A);
        p.ready(
            id,
            Ok(pcm(Arc::new(vec![0.4; 48_000]), 1, 48_000)),
            1.,
            || Ok(c),
        );
        assert!(peak(&heard.by_ref().take(1_000).collect::<Vec<_>>()) > 0.3);
        p.stop();
        assert_eq!(p.playing(), None);
        heard.by_ref().take(4_800).for_each(drop);
        assert_eq!(peak(&heard.take(1_000).collect::<Vec<_>>()), 0.);
    }

    #[test]
    fn a_new_choice_silences_the_old_clip_before_it_is_decoded() {
        let (c, mut heard) = card(1, 48_000);
        let mut p = Playback::default();
        let id = p.request(A);
        let long = pcm(Arc::new(vec![0.4; 48_000]), 1, 48_000);
        let held = Arc::downgrade(&long.samples);
        p.ready(id, Ok(long), 1., || Ok(c));
        assert!(peak(&heard.by_ref().take(1_000).collect::<Vec<_>>()) > 0.3);
        p.request(B);
        assert!(!p.sounding());
        assert_eq!(p.playing(), Some(B));
        assert_eq!(peak(&heard.by_ref().take(4_800).collect::<Vec<_>>()), 0.);
        drop(heard);
        assert!(held.upgrade().is_none(), "the old clip is still in memory");
    }

    #[test]
    fn a_finished_clip_is_cleared_after_its_last_sound() {
        let (c, mut heard) = card(2, 48_000);
        let mut p = Playback::default();
        let id = p.request(A);
        p.ready(id, Ok(tone(2, 48_000, 440., 0.1)), 1., || Ok(c));
        let start = Instant::now();
        heard.by_ref().take(4_800).for_each(drop); // the first half
        p.poll(start);
        p.poll(start + TAIL);
        assert_eq!(p.playing(), Some(A), "cleared too early");
        heard.by_ref().take(9_600).for_each(drop);
        p.poll(start);
        p.poll(start + TAIL / 2);
        assert!(p.sounding(), "the end would be cut off");
        p.poll(start + TAIL);
        assert!(p.playing().is_none() && !p.sounding());
        // The same clip can be played again.
        let (c, heard) = card(2, 48_000);
        let id = p.request(A);
        assert_eq!(
            p.ready(id, Ok(tone(2, 48_000, 440., 0.1)), 1., || Ok(c)),
            Some(Ok(()))
        );
        assert!(peak(&heard.take(2_000).collect::<Vec<_>>()) > 0.3);
    }

    #[test]
    fn a_card_that_stops_taking_sound_does_not_play_forever() {
        let (c, _heard) = card(1, 48_000);
        let mut p = Playback::default();
        let id = p.request(A);
        p.ready(id, Ok(tone(1, 48_000, 440., 1.)), 1., || Ok(c));
        let start = Instant::now();
        p.poll(start + Duration::from_secs(4));
        assert_eq!(p.playing(), Some(A));
        p.poll(start + Duration::from_secs(1) + LATE);
        assert!(p.playing().is_none() && !p.sounding());
    }

    #[test]
    fn a_clip_that_is_still_loading_is_not_cleared() {
        let mut p = Playback::<Card>::default();
        p.request(A);
        p.poll(Instant::now() + Duration::from_secs(600));
        assert_eq!(p.playing(), Some(A));
    }

    fn wav(channels: u16, rate: u32, frames: usize) -> Decoder {
        let data = frames as u32 * u32::from(channels);
        let mut b = b"RIFF".to_vec();
        b.extend((36 + data).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0]);
        b.extend(channels.to_le_bytes());
        b.extend(rate.to_le_bytes());
        b.extend((rate * u32::from(channels)).to_le_bytes());
        b.extend(channels.to_le_bytes());
        b.extend([8, 0]);
        b.extend(b"data");
        b.extend(data.to_le_bytes());
        b.resize(b.len() + data as usize, 192);
        Decoder::open_source(Box::new(std::io::Cursor::new(b)), None).unwrap()
    }

    #[test]
    fn long_clips_stay_within_the_memory_limit_in_whole_frames() {
        for channels in [1, 2, 6, 7] {
            let clip = decode_part(wav(channels, 48_000, 48_000), || true, 100_003).unwrap();
            let want = 48_000 * usize::from(channels);
            let limit = 100_003 / usize::from(channels) * usize::from(channels);
            assert_eq!(clip.samples.len(), want.min(limit));
            assert!(clip.samples.capacity() <= limit, "{channels} channels");
            assert_eq!((clip.channels, clip.rate), (channels, 48_000));
        }
        // Two minutes at most, however small the file's format is.
        let clip = decode_part(wav(1, 100, 13_000), || true, MAX_SAMPLES).unwrap();
        assert_eq!(clip.samples.len(), 12_000);
        assert_eq!(clip.part(), "first 2 minutes");
        // The largest format that the decoder accepts
        assert!(max_samples(32, 768_000, MAX_SAMPLES) * 4 <= 256 << 20);
        assert_eq!(max_samples(6, 48_000, MAX_SAMPLES), 6 * 48_000 * 120);
        let cut = pcm(Arc::new(vec![0.; MAX_SAMPLES]), 32, 768_000);
        assert_eq!(cut.part(), "first 3 seconds, to limit memory use");
    }

    #[test]
    fn decoding_ends_when_another_clip_is_chosen() {
        let mut p = Playback::<Card>::default();
        let first = p.request(A);
        let wanted = p.wanted(first);
        assert!(wanted());
        let (p, calls) = (RefCell::new(p), std::cell::Cell::new(0));
        let choose_another = || {
            calls.set(calls.get() + 1);
            if calls.get() == 3 {
                p.borrow_mut().request(B);
            }
            wanted()
        };
        let r = decode_part(wav(1, 48_000, 480_000), choose_another, MAX_SAMPLES);
        assert!(r.is_err() && calls.get() == 3);
    }

    #[test]
    fn stop_while_decoding_prevents_the_sound() {
        let mut p = Playback::default();
        let id = p.request(A);
        p.stop();
        assert_eq!(
            p.ready(id, Ok(tone(1, 48_000, 440., 0.1)), 1., unused),
            None
        );
        assert_eq!(p.playing(), None);
    }

    #[test]
    fn only_the_newest_choice_plays_whatever_order_decoding_ends_in() {
        let mut p = Playback::default();
        let first = p.request(A);
        let second = p.request(B);
        let (c, heard) = card(1, 48_000);
        let quiet = pcm(Arc::new(vec![0.1; 4_800]), 1, 48_000);
        assert_eq!(p.ready(second, Ok(quiet), 1., || Ok(c)), Some(Ok(())));
        assert_eq!(
            p.ready(first, Ok(tone(1, 48_000, 440., 0.1)), 1., unused),
            None
        );
        // A late failure of the old choice must not stop the new one either.
        assert_eq!(p.ready(first, Err("late".into()), 1., unused), None);
        assert_eq!(p.playing(), Some(B));
        let v: Vec<f32> = heard.skip(1_000).take(1_000).collect();
        assert!(v.iter().all(|s| (s - 0.1).abs() < 0.01));
    }

    #[test]
    fn the_same_clip_can_be_restarted_but_an_old_decode_cannot_start_it_twice() {
        let mut p = Playback::default();
        let first = p.request(A);
        let again = p.request(A);
        assert_ne!(first, again);
        assert_eq!(
            p.ready(first, Ok(tone(1, 48_000, 440., 0.1)), 1., unused),
            None
        );
        let (c, _heard) = card(1, 48_000);
        assert_eq!(
            p.ready(again, Ok(tone(1, 48_000, 440., 0.1)), 1., || Ok(c)),
            Some(Ok(()))
        );
    }

    /// Uses this computer's real output if it has one. Either way the application must not panic.
    #[test]
    fn the_real_default_device_works_or_is_reported_as_missing() {
        let mut p = Playback::default();
        let id = p.request(A);
        match p.ready(id, Ok(tone(2, 44_100, 440., 0.05)), 0., open_default_device) {
            Some(Ok(())) => assert_eq!(p.playing(), Some(A)),
            Some(Err(e)) => {
                assert!(e.starts_with("No audio output device: "), "{e}");
                assert_eq!(p.playing(), None);
            }
            None => panic!("the newest request was ignored"),
        }
        p.stop();
    }
}
