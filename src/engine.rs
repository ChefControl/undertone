//! Ties listening, deciding and the music players together.

use std::fs;
use std::time::Instant;

use crate::audio::{self, Listener, MicPermission, Streams, Target};
use crate::duck::{self, Ducker, Player, SpeechGate};
use crate::files::{log, rescue_path};
use crate::player::{App, PLAYERS};
use crate::settings::Settings;

/// How often to look for new processes, players, microphones and permissions.
pub const LOOK_AROUND: f64 = 0.25;

/// One side of the conversation.
struct Talker {
    name: &'static str,
    gate: SpeechGate,
    talking: bool,
    since: f64,
    peak: f32,
}

impl Talker {
    fn new(name: &'static str, gate: SpeechGate) -> Self {
        Talker { name, gate, talking: false, since: 0.0, peak: 0.0 }
    }

    fn update(&mut self, now: f64, (score, peak): (f32, f32)) {
        let talking = self.gate.update_voice(now, score);
        self.peak = self.peak.max(peak);
        if talking == self.talking {
            return;
        }
        self.talking = talking;
        if talking {
            self.since = now;
            log(&format!("{} started talking", self.name));
        } else {
            let length = now - self.since - self.gate.hold;
            let db = 20.0 * self.peak.log10();
            log(&format!("{} stopped talking after {length:.1}s, peak {db:.0} dB", self.name));
        }
        self.peak = 0.0;
    }
}

/// A sound from Claude's app, which may or may not turn out to be speech.
struct Sound {
    since: f64,
    speech: bool,
    best_score: f32,
}

pub struct Engine {
    start: Instant,
    listener: Listener,
    claude: Talker,
    you: Talker,
    players: Vec<Ducker<App>>,
    pub settings: Settings,
    mic_permission: MicPermission,
    streams: Streams,
    test_until: f64,
    looked_around: f64,
    heard_anything: bool,
    any_sound: SpeechGate,
    sound: Option<Sound>,
    /// Volumes in the rescue file.
    saved: Vec<Option<i32>>,
    /// Players already contacted since they opened.
    greeted: Vec<bool>,
}

impl Engine {
    pub fn new(target: Target, settings: Settings) -> Self {
        let players: Vec<_> =
            PLAYERS.iter().map(|&(name, id)| Ducker::new(App::new(name, id))).collect();
        let mut engine = Engine {
            start: Instant::now(),
            listener: Listener::new(target),
            claude: Talker::new("claude", SpeechGate::for_claude()),
            you: Talker::new("you", SpeechGate::for_mic()),
            saved: vec![None; players.len()],
            greeted: vec![false; players.len()],
            players,
            settings,
            mic_permission: audio::mic_permission(),
            streams: Streams::default(),
            test_until: 0.0,
            looked_around: f64::NEG_INFINITY,
            heard_anything: false,
            any_sound: SpeechGate::new(),
            sound: None,
        };
        engine.rescue();
        engine
    }

    fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    /// Lowers the music for three seconds, as if someone were talking.
    pub fn try_it(&mut self) {
        self.test_until = self.now() + 3.0;
    }

    pub fn tick(&mut self) {
        let now = self.now();
        if now - self.looked_around >= LOOK_AROUND {
            self.looked_around = now;
            self.look_around();
        }

        let heard = self.listener.take_output();
        self.heard_anything |= heard.1 > 0.0;
        self.claude.update(now, heard);
        self.note_other_sounds(now, heard);
        self.you.update(now, self.listener.take_mic().unwrap_or((0.0, 0.0)));

        let lower = self.settings.enabled && self.someone_talks(now);
        for d in &mut self.players {
            d.tick(now, lower, self.settings.level as f64 / 100.0);
        }
        self.save_rescue();
    }

    fn someone_talks(&self, now: f64) -> bool {
        self.claude.talking || self.you.talking || now < self.test_until
    }

    /// Nothing is playing, recording or fading, so ticks can be far apart.
    pub fn is_idle(&self) -> bool {
        self.streams == Streams::default() && !self.someone_talks(self.now()) && !self.is_lowered()
    }

    /// Whether any music is lowered or still on its way back up.
    pub fn is_lowered(&self) -> bool {
        self.players.iter().any(|d| d.original().is_some())
    }

    fn look_around(&mut self) {
        self.greet_players();
        if let Some(line) = self.listener.refresh() {
            log(&line);
        }
        let permission = audio::mic_permission();
        if permission != self.mic_permission {
            log(&format!("mic permission: {permission:?}"));
            self.mic_permission = permission;
        }
        let wanted = self.settings.enabled
            && self.settings.while_i_talk
            && permission == MicPermission::Granted;
        if let Some(line) = self.listener.refresh_mic(wanted) {
            log(&line);
        }
        let streams = self.listener.streams();
        if streams != self.streams {
            let word = |open| if open { "open" } else { "closed" };
            let (output, mic) = (word(streams.output_open), word(streams.mic_open));
            log(&format!("claude's output is {output}, its mic is {mic}"));
            self.streams = streams;
        }
    }

    /// The first message to a player is slow and may bring up a permission
    /// prompt, so send it when the player opens, not when Claude starts talking.
    fn greet_players(&mut self) {
        for (d, greeted) in self.players.iter_mut().zip(&mut self.greeted) {
            let running = d.player.is_running();
            if running && !*greeted {
                let ok = d.player.status().is_some();
                log(&format!("{}: {}", d.player.name, if ok { "ready" } else { "no access" }));
            }
            *greeted = running;
        }
    }

    /// Logs sounds that weren't taken for speech, to check none were missed.
    fn note_other_sounds(&mut self, now: f64, (score, peak): (f32, f32)) {
        let on = self.any_sound.update(now, peak);
        let speech = self.claude.talking;
        match &mut self.sound {
            None if on => self.sound = Some(Sound { since: now, speech, best_score: score }),
            Some(sound) if on => {
                sound.speech |= speech;
                sound.best_score = sound.best_score.max(score);
            }
            Some(sound) => {
                if !sound.speech {
                    let length = now - sound.since - self.any_sound.hold;
                    let score = sound.best_score;
                    log(&format!("ignored a {length:.1}s sound, voice score {score:.2}"));
                }
                self.sound = None;
            }
            None => {}
        }
    }

    /// Puts volumes back that an earlier run left lowered.
    fn rescue(&mut self) {
        let Ok(text) = fs::read_to_string(rescue_path()) else { return };
        for line in text.lines() {
            if let Some((name, volume)) = line.split_once('=')
                && let Ok(volume) = volume.parse()
                && let Some(d) = self.players.iter_mut().find(|d| d.player.name == name)
            {
                log(&format!("{name}: putting volume back to {volume} after an unclean exit"));
                duck::put_back(&mut d.player, volume);
            }
        }
        let _ = fs::remove_file(rescue_path());
    }

    fn save_rescue(&mut self) {
        let originals: Vec<_> = self.players.iter().map(|d| d.original()).collect();
        if originals == self.saved {
            return;
        }
        let mut text = String::new();
        for ((d, old), new) in self.players.iter().zip(&self.saved).zip(&originals) {
            let name = d.player.name;
            match (old, new) {
                (None, Some(v)) => log(&format!("{name}: lowering from {v}")),
                (Some(_), None) => log(&format!("{name}: done")),
                _ => {}
            }
            if let Some(v) = new {
                text += &format!("{name}={v}\n");
            }
        }
        let _ = if text.is_empty() {
            fs::remove_file(rescue_path())
        } else {
            fs::write(rescue_path(), text)
        };
        self.saved = originals;
    }

    pub fn describe(&self) -> &'static str {
        if !self.settings.enabled {
            "Off"
        } else if self.claude.talking {
            "Claude is speaking"
        } else if self.you.talking {
            "You're talking"
        } else if !self.listener.is_listening() {
            "Waiting for Claude to open"
        } else if self.settings.while_i_talk && self.mic_permission == MicPermission::Denied {
            "Listening to Claude only (microphone not allowed)"
        } else if !self.heard_anything {
            "Listening (no sound from Claude yet)"
        } else {
            "Listening"
        }
    }

    pub fn shut_down(&mut self) {
        for d in &mut self.players {
            d.restore();
        }
        self.save_rescue();
        log("quit");
    }
}
