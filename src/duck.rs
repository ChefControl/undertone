//! Decides when someone is speaking and how loud the music should be.
//! No system calls here, so all of it can be tested.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerStatus {
    pub playing: bool,
    pub volume: i32,
}

pub trait Player {
    /// `None` when the player isn't running or can't be controlled.
    fn status(&mut self) -> Option<PlayerStatus>;
    fn set_volume(&mut self, volume: i32);
}

/// Turns loudness into "speaking" or "not speaking". Times are in seconds.
pub struct SpeechGate {
    threshold: f32,
    /// Sound must last this long to count, so clicks are ignored.
    onset: f64,
    /// Stay on through gaps this long, so pauses between sentences don't count.
    pub hold: f64,
    /// How voice-like a sound must be to start, and then to carry on.
    start: f32,
    carry_on: f32,
    loud_since: Option<f64>,
    last_loud: f64,
    speaking: bool,
}

impl SpeechGate {
    /// For the person talking. Coughs, throat clearing and sniffs score up to
    /// about 0.86, and words pass 0.9 within about 0.4 s. People pause to think,
    /// so it holds on longer.
    pub fn for_mic() -> Self {
        SpeechGate { start: 0.9, carry_on: 0.8, onset: 0.0, hold: 1.6, ..SpeechGate::new() }
    }

    /// For an app's output. Alerts and chimes score up to about 0.87, and
    /// speech passes 0.9 within about 0.2 s. After that the bar is lower, so
    /// the music doesn't bounce mid-sentence.
    pub fn for_app() -> Self {
        SpeechGate { start: 0.9, onset: 0.0, ..SpeechGate::new() }
    }

    /// Like `update`, but from a voice score instead of loudness.
    pub fn update_voice(&mut self, now: f64, score: f32) -> bool {
        let bar = if self.speaking { self.carry_on } else { self.start };
        self.update(now, if score >= bar { 1.0 } else { 0.0 })
    }

    pub fn new() -> Self {
        SpeechGate {
            threshold: 0.003, // about -50 dBFS
            onset: 0.05,
            hold: 0.9,
            start: 0.5,
            carry_on: 0.5,
            loud_since: None,
            last_loud: f64::NEG_INFINITY,
            speaking: false,
        }
    }

    pub fn update(&mut self, now: f64, peak: f32) -> bool {
        if peak >= self.threshold {
            // Short dips inside a word don't restart the onset clock.
            if now - self.last_loud > 0.15 {
                self.loud_since = None;
            }
            let since = *self.loud_since.get_or_insert(now);
            self.last_loud = now;
            if now - since >= self.onset {
                self.speaking = true;
            }
        } else if now - self.last_loud > self.hold {
            self.speaking = false;
        }
        self.speaking
    }
}

const FADE_DOWN: f64 = 0.15;
const FADE_UP: f64 = 0.9;
const POLL: f64 = 0.4;
/// Spotify reports a volume one lower than the one it was given.
const ROUNDING: i32 = 2;

#[derive(Debug, PartialEq)]
enum State {
    Idle,
    /// `gain` is 1.0 at the user's own volume and `depth` when fully lowered.
    Ducked {
        original: i32,
        last_set: i32,
        gain: f64,
    },
    /// The user changed the volume mid-speech. Leave it until speech ends.
    HandsOff,
}

pub struct Ducker<P: Player> {
    pub player: P,
    state: State,
    last_tick: f64,
    last_poll: f64,
}

impl<P: Player> Ducker<P> {
    pub fn new(player: P) -> Self {
        Ducker { player, state: State::Idle, last_tick: 0.0, last_poll: f64::NEG_INFINITY }
    }

    /// The volume to go back to, while the music is lowered.
    pub fn original(&self) -> Option<i32> {
        match self.state {
            State::Ducked { original, .. } => Some(original),
            _ => None,
        }
    }

    pub fn tick(&mut self, now: f64, speaking: bool, depth: f64) {
        let dt = (now - self.last_tick).clamp(0.0, 0.2);
        self.last_tick = now;
        match self.state {
            State::Idle if speaking && now - self.last_poll >= POLL => {
                self.last_poll = now;
                if let Some(s) = self.player.status().filter(|s| s.playing && s.volume > 0) {
                    self.state =
                        State::Ducked { original: s.volume, last_set: s.volume, gain: 1.0 };
                }
            }
            State::Idle => {
                if !speaking {
                    self.last_poll = f64::NEG_INFINITY; // react at once next time
                }
            }
            State::HandsOff => {
                if !speaking {
                    self.state = State::Idle;
                }
            }
            State::Ducked { original, last_set, gain } => {
                if now - self.last_poll >= POLL {
                    self.last_poll = now;
                    match self.player.status() {
                        None => {
                            self.state = State::Idle;
                            return;
                        }
                        Some(s) if (s.volume - last_set).abs() > ROUNDING => {
                            self.state = if speaking { State::HandsOff } else { State::Idle };
                            return;
                        }
                        Some(_) => {}
                    }
                }
                let span = (1.0 - depth).max(0.01);
                let gain = if speaking {
                    (gain - span * dt / FADE_DOWN).max(depth)
                } else {
                    (gain + span * dt / FADE_UP).min(1.0)
                };
                if gain >= 1.0 && !speaking {
                    self.restore();
                    return;
                }
                let volume = (original as f64 * gain).round() as i32;
                if volume != last_set {
                    self.player.set_volume(volume);
                }
                self.state = State::Ducked { original, last_set: volume, gain };
            }
        }
    }

    /// Puts the user's volume back right away.
    pub fn restore(&mut self) {
        if let State::Ducked { original, .. } = self.state {
            put_back(&mut self.player, original);
        }
        self.state = State::Idle;
    }
}

/// Sets `volume` and corrects for a player that reports one less, so repeated
/// ducking doesn't slowly turn the music down.
pub fn put_back(player: &mut impl Player, volume: i32) {
    player.set_volume(volume);
    if player.status().is_some_and(|s| s.volume == volume - 1) && volume < 100 {
        player.set_volume(volume + 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        playing: bool,
        volume: i32,
        loses_one: bool,
        lowest: i32,
    }
    impl Player for Fake {
        fn status(&mut self) -> Option<PlayerStatus> {
            Some(PlayerStatus { playing: self.playing, volume: self.volume })
        }
        fn set_volume(&mut self, v: i32) {
            self.volume = if self.loses_one && v > 0 && v < 100 { v - 1 } else { v };
            self.lowest = self.lowest.min(self.volume);
        }
    }
    fn ducker(volume: i32) -> Ducker<Fake> {
        Ducker::new(Fake { playing: true, volume, loses_one: false, lowest: 100 })
    }
    fn run(d: &mut Ducker<Fake>, from: f64, to: f64, speaking: bool) {
        let mut t = from;
        while t < to {
            d.tick(t, speaking, 0.2);
            t += 0.03;
        }
    }

    #[test]
    fn lowers_quickly_then_restores() {
        let mut d = ducker(60);
        run(&mut d, 10.0, 10.3, true);
        assert_eq!(d.player.volume, 12);
        run(&mut d, 10.3, 10.8, false);
        assert!(d.player.volume > 12 && d.player.volume < 60, "fades, not jumps");
        run(&mut d, 10.8, 12.0, false);
        assert_eq!(d.player.volume, 60);
        assert_eq!(d.original(), None);
    }

    #[test]
    fn speech_resuming_mid_fade_keeps_the_original_volume() {
        let mut d = ducker(60);
        run(&mut d, 10.0, 11.0, true);
        run(&mut d, 11.0, 11.4, false);
        run(&mut d, 11.4, 12.0, true);
        assert_eq!(d.player.volume, 12);
        run(&mut d, 12.0, 14.0, false);
        assert_eq!(d.player.volume, 60);
    }

    #[test]
    fn user_volume_change_wins() {
        let mut d = ducker(60);
        run(&mut d, 10.0, 11.0, true);
        d.player.volume = 35;
        run(&mut d, 11.0, 12.0, true);
        assert_eq!(d.player.volume, 35);
        run(&mut d, 12.0, 14.0, false);
        assert_eq!(d.player.volume, 35);
    }

    #[test]
    fn leaves_paused_music_alone() {
        let mut d = ducker(60);
        d.player.playing = false;
        run(&mut d, 10.0, 11.0, true);
        assert_eq!(d.player.volume, 60);
        d.player.playing = true; // started while Claude talks
        run(&mut d, 11.0, 12.0, true);
        assert_eq!(d.player.volume, 12);
    }

    #[test]
    fn pausing_mid_speech_still_restores() {
        let mut d = ducker(60);
        run(&mut d, 10.0, 11.0, true);
        d.player.playing = false;
        run(&mut d, 11.0, 14.0, false);
        assert_eq!(d.player.volume, 60);
    }

    #[test]
    fn volume_does_not_drift_over_many_replies() {
        let mut d = ducker(60);
        d.player.loses_one = true;
        for i in 0..50 {
            let t = 10.0 + i as f64 * 5.0;
            run(&mut d, t, t + 2.0, true);
            run(&mut d, t + 2.0, t + 5.0, false);
        }
        assert_eq!(d.player.volume, 60);
    }

    fn gate(levels: &[(f64, f32)]) -> Vec<bool> {
        let mut g = SpeechGate::new();
        let mut t = 100.0;
        let mut states = Vec::new();
        for &(len, peak) in levels {
            let end = t + len;
            while t < end {
                g.update(t, peak);
                t += 0.03;
            }
            states.push(g.speaking);
        }
        states
    }

    #[test]
    fn gate_ignores_silence_and_clicks() {
        assert_eq!(gate(&[(5.0, 0.0), (0.03, 0.5), (1.0, 0.0)]), [false, false, false]);
        assert_eq!(gate(&[(0.03, 0.5), (0.5, 0.0), (0.03, 0.5)]), [false, false, false]);
    }

    #[test]
    fn app_gate_starts_high_and_carries_on_lower() {
        let mut g = SpeechGate::for_app();
        assert!(!g.update_voice(10.0, 0.85), "a chime");
        assert!(!g.update_voice(10.5, 0.85));
        assert!(g.update_voice(11.0, 0.92));
        assert!(g.update_voice(12.5, 0.6), "a softer part of the sentence");
        assert!(!g.update_voice(13.5, 0.4));
    }

    #[test]
    fn mic_gate_bridges_thinking_pauses() {
        let mut g = SpeechGate::for_mic();
        let mut run = |voice, from: f64, secs: f64| {
            let mut t = from;
            while t < from + secs {
                g.update_voice(t, if voice { 0.95 } else { 0.0 });
                t += 0.03;
            }
            g.speaking
        };
        assert!(run(true, 10.0, 1.0));
        assert!(run(false, 11.0, 1.2));
        assert!(!run(false, 12.2, 1.0));
    }

    #[test]
    fn gate_bridges_sentence_gaps_but_ends_after_speech() {
        assert_eq!(
            gate(&[(1.0, 0.2), (0.6, 0.0), (1.0, 0.2), (1.2, 0.0)]),
            [true, true, true, false]
        );
    }
}
