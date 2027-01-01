//! Local audio preview: which clip is playing, and the sound output that plays it.
//!
//! Decoding runs in the background, so its result can arrive after the person pressed Stop or chose
//! another clip. Each request has a number, and only the newest one may start a sound.
use crate::app::Pcm;
use rodio::{ChannelCount, SampleRate, Source, mixer::Mixer};
use std::{num::NonZero, sync::Arc, time::Duration};

/// Somewhere to play sound. The application uses a real device; tests read the mixed samples instead.
pub trait Output {
    fn mixer(&self) -> &Mixer;
}
impl Output for rodio::MixerDeviceSink {
    fn mixer(&self) -> &Mixer {
        self.mixer()
    }
}

/// One decoded clip as a single unbroken span.
///
/// rodio's own `SamplesBuffer` is converted in pieces of 32,768 samples, and its `Player` starts with
/// a short silence in another format. Both lose the channel order of a clip whose channel count does
/// not divide those pieces, such as 5.1 sound, so this application uses neither.
struct Clip {
    samples: Arc<Vec<f32>>,
    next: usize,
    channels: ChannelCount,
    rate: SampleRate,
    gain: f32,
}
impl Iterator for Clip {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        let s = self.samples.get(self.next)?;
        self.next += 1;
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

pub struct Playback<D: Output = rodio::MixerDeviceSink> {
    /// Media index, and whether it is the processed version.
    playing: Option<(usize, bool)>,
    request: u64,
    /// Open only while a clip is selected. Closing it stops the sound.
    output: Option<D>,
}
impl<D: Output> Default for Playback<D> {
    fn default() -> Self {
        Self {
            playing: None,
            request: 0,
            output: None,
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
    /// Selects a clip and returns the request number to pass to [`Self::ready`] once it is decoded.
    pub fn request(&mut self, clip: (usize, bool)) -> u64 {
        self.playing = Some(clip);
        self.request += 1;
        self.request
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
        if request != self.request {
            return None;
        }
        self.output = None;
        let started = pcm.and_then(|Pcm(samples, channels, rate)| {
            let (Some(channels), Some(rate)) = (NonZero::new(channels), NonZero::new(rate)) else {
                return Err("Playback failed: invalid channel count or sample rate".into());
            };
            let device = open()?;
            device.mixer().add(Clip {
                samples,
                next: 0,
                channels,
                rate,
                gain,
            });
            self.output = Some(device);
            Ok(())
        });
        if started.is_err() {
            self.playing = None;
        }
        Some(started)
    }
    pub fn stop(&mut self) {
        self.request += 1;
        self.playing = None;
        self.output = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::mixer::{MixerSource, mixer};
    use std::{
        cell::RefCell,
        rc::Rc,
        sync::atomic::{AtomicBool, Ordering},
    };

    const A: (usize, bool) = (0, false);
    const B: (usize, bool) = (0, true);

    /// A pretend sound card. `Heard` is what it plays; like a real one, it is silent once closed.
    struct Card(Mixer, Arc<AtomicBool>);
    impl Output for Card {
        fn mixer(&self) -> &Mixer {
            &self.0
        }
    }
    impl Drop for Card {
        fn drop(&mut self) {
            self.1.store(true, Ordering::Relaxed);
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
        (Card(m, closed.clone()), Heard(heard, closed))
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
        Pcm(Arc::new(v), channels, rate)
    }
    /// Plays one clip on a pretend card and returns everything heard, up to `seconds`.
    fn play(pcm: Pcm, gain: f32, out_channels: u16, out_rate: u32, seconds: f32) -> Vec<f32> {
        let (c, heard) = card(out_channels, out_rate);
        let mut p = Playback::default();
        let id = p.request(A);
        assert_eq!(p.ready(id, Ok(pcm), gain, || Ok(c)), Some(Ok(())));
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
                Pcm(Arc::new(vec![0.25; samples]), 1, rate),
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
        for channels in 1..=32u16 {
            let frame: Vec<f32> = (1..=channels).map(|c| f32::from(c) / 100.).collect();
            for (out, rate) in [(1, 44_100), (2, 48_000), (6, 48_000), (8, 48_000)] {
                let clip = Pcm(Arc::new(frame.repeat(44_100)), channels, 44_100);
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
            Pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000),
            1.,
            2,
            48_000,
            0.05,
        );
        assert!((mono[2_000] - 0.4).abs() < 0.01 && (mono[2_001] - 0.4).abs() < 0.01);
        let samples = [0.1, 0.3].repeat(4_800);
        let stereo = play(Pcm(Arc::new(samples), 2, 48_000), 1., 2, 48_000, 0.05);
        assert!((stereo[2_000] - 0.1).abs() < 0.01 && (stereo[2_001] - 0.3).abs() < 0.01);
    }

    #[test]
    fn gain_changes_the_level() {
        for gain in [0.05, 0.5, 1., 1.5] {
            let heard = play(
                Pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000),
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
            peak(&play(Pcm(Arc::new(vec![]), 2, 48_000), 1., 2, 48_000, 0.05)),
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
                Ok(Pcm(Arc::new(vec![0.1; 8]), channels, rate)),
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
        let clip = || Ok(Pcm(Arc::new(vec![0.4; 4_800]), 1, 48_000));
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
            Ok(Pcm(Arc::new(vec![0.4; 48_000]), 1, 48_000)),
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
            Ok(Pcm(Arc::new(vec![0.4; 48_000]), 1, 48_000)),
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
        let quiet = Pcm(Arc::new(vec![0.1; 4_800]), 1, 48_000);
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
