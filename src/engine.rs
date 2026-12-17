//! Ties listening, deciding and the music players together.

use std::fs;
use std::mem;
use std::time::Instant;

use crate::audio::{self, Listener, MicListener, MicPermission, Processes, Streams, Target};
use crate::duck::{self, Ducker, Player, SpeechGate};
use crate::files::{log, rescue_path};
use crate::player::{App, PLAYERS};
use crate::settings::{Settings, level_name};

/// How often to look for new processes, players, microphones and permissions.
pub const LOOK_AROUND: f64 = 0.25;

/// One side of the conversation.
struct Talker {
    name: String,
    gate: SpeechGate,
    talking: bool,
    since: f64,
    peak: f32,
}

impl Talker {
    fn new(name: String, gate: SpeechGate) -> Self {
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

/// A sound from an app, which may or may not turn out to be speech.
struct Sound {
    since: f64,
    speech: bool,
    best_score: f32,
}

/// One app to listen to.
struct Source {
    target: Target,
    listener: Listener,
    talker: Talker,
    streams: Streams,
    heard_anything: bool,
    any_sound: SpeechGate,
    sound: Option<Sound>,
}

impl Source {
    fn new(target: Target) -> Self {
        Source {
            listener: Listener::new(target.clone()),
            talker: Talker::new(target.name(), SpeechGate::for_app()),
            target,
            streams: Streams::default(),
            heard_anything: false,
            any_sound: SpeechGate::new(),
            sound: None,
        }
    }

    fn listen(&mut self, now: f64) {
        let heard = self.listener.take_output();
        self.heard_anything |= heard.1 > 0.0;
        self.talker.update(now, heard);
        self.note_other_sounds(now, heard);
    }

    /// Logs sounds that weren't taken for speech, to check none were missed.
    fn note_other_sounds(&mut self, now: f64, (score, peak): (f32, f32)) {
        let on = self.any_sound.update(now, peak);
        let speech = self.talker.talking;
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
                    log(&format!(
                        "{}: ignored a {length:.1}s sound, voice score {score:.2}",
                        self.talker.name
                    ));
                }
                self.sound = None;
            }
            None => {}
        }
    }

    fn look_around(&mut self, all: &Processes) {
        let name = &self.talker.name;
        if let Some(line) = self.listener.refresh(all) {
            log(&format!("{name}: {line}"));
        }
        let streams = self.listener.streams();
        if streams != self.streams {
            let word = |open| if open { "open" } else { "closed" };
            let (output, mic) = (word(streams.output_open), word(streams.mic_open));
            log(&format!("{name}: output is {output}, mic is {mic}"));
            self.streams = streams;
        }
    }
}

/// Whom to listen to: nobody while Undertone is off.
fn targets(only: Option<&Target>, settings: &Settings) -> Vec<Target> {
    match only {
        _ if !settings.enabled => Vec::new(),
        Some(target) => vec![target.clone()],
        None => settings.apps.iter().cloned().map(Target::App).collect(),
    }
}

pub struct Engine {
    start: Instant,
    /// What the command line asked for, instead of the apps in the settings.
    only: Option<Target>,
    processes: Processes,
    sources: Vec<Source>,
    mics: MicListener,
    you: Talker,
    players: Vec<Ducker<App>>,
    pub settings: Settings,
    mic_permission: MicPermission,
    test_until: f64,
    looked_around: f64,
    /// Volumes in the rescue file.
    saved: Vec<Option<i32>>,
    /// Players already contacted since they opened.
    greeted: Vec<bool>,
}

impl Engine {
    pub fn new(only: Option<Target>, settings: Settings) -> Self {
        let players: Vec<_> =
            PLAYERS.iter().map(|&(name, id)| Ducker::new(App::new(name, id))).collect();
        let mut engine = Engine {
            start: Instant::now(),
            only,
            processes: Processes::default(),
            sources: Vec::new(),
            mics: MicListener::default(),
            you: Talker::new("you".into(), SpeechGate::for_mic()),
            saved: vec![None; players.len()],
            greeted: vec![false; players.len()],
            players,
            settings,
            mic_permission: audio::mic_permission(),
            test_until: 0.0,
            looked_around: f64::NEG_INFINITY,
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

        for source in &mut self.sources {
            source.listen(now);
        }
        self.you.update(now, self.mics.take());

        let lower = self.settings.enabled && self.someone_talks(now);
        for d in &mut self.players {
            d.tick(now, lower, self.settings.level as f64 / 100.0);
        }
        self.save_rescue();
    }

    fn speaker(&self) -> Option<&str> {
        self.sources.iter().find(|s| s.talker.talking).map(|s| s.talker.name.as_str())
    }

    fn someone_talks(&self, now: f64) -> bool {
        self.speaker().is_some() || self.you.talking || now < self.test_until
    }

    /// Nothing is playing, recording or fading, so ticks can be far apart.
    pub fn is_idle(&self) -> bool {
        self.sources.iter().all(|s| s.streams == Streams::default())
            && !self.someone_talks(self.now())
            && !self.is_lowered()
    }

    /// Whether any music is lowered or still on its way back up.
    pub fn is_lowered(&self) -> bool {
        self.players.iter().any(|d| d.original().is_some())
    }

    fn look_around(&mut self) {
        self.greet_players();
        self.pick_sources();
        self.processes.refresh();
        for source in &mut self.sources {
            source.look_around(&self.processes);
        }
        let permission = audio::mic_permission();
        if permission != self.mic_permission {
            log(&format!("mic permission: {permission:?}"));
            self.mic_permission = permission;
        }
        let wanted = self.settings.enabled
            && self.settings.while_i_talk
            && permission == MicPermission::Granted;
        let mut in_use: Vec<_> =
            self.sources.iter().filter(|_| wanted).flat_map(|s| s.listener.mics_in_use()).collect();
        in_use.sort_unstable();
        in_use.dedup();
        for line in self.mics.follow(&in_use) {
            log(&line);
        }
    }

    /// Whether the menu's choice of apps counts.
    pub fn apps_can_change(&self) -> bool {
        self.only.is_none()
    }

    /// Starts and stops listening as apps are chosen, leaving the others alone.
    fn pick_sources(&mut self) {
        let wanted = targets(self.only.as_ref(), &self.settings);
        if self.sources.iter().map(|s| &s.target).eq(&wanted) {
            return;
        }
        let mut old = mem::take(&mut self.sources);
        for target in wanted {
            let kept = old.iter().position(|s| s.target == target);
            let source = kept.map(|i| old.swap_remove(i)).unwrap_or_else(|| Source::new(target));
            self.sources.push(source);
        }
        let names: Vec<_> = self.sources.iter().map(|s| s.talker.name.as_str()).collect();
        let names = if names.is_empty() { "none".into() } else { names.join(", ") };
        log(&format!("apps to listen to: {names}"));
    }

    /// The first message to a player is slow and may bring up a permission
    /// prompt, so send it when the player opens, not when someone starts talking.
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

    pub fn describe(&self) -> String {
        let apps = match &self.sources[..] {
            [one] => &one.talker.name,
            _ => "your apps",
        };
        if !self.settings.enabled {
            "Off".into()
        } else if let Some(name) = self.speaker() {
            format!("{name} is speaking")
        } else if self.you.talking {
            "You're talking".into()
        } else if self.is_trying() {
            format!("Trying {}", level_name(self.settings.level).to_lowercase())
        } else if self.sources.is_empty() {
            "No apps chosen".into()
        } else if !self.sources.iter().any(|s| s.listener.is_listening()) {
            format!("Waiting for {apps}")
        } else if self.settings.while_i_talk && self.mic_permission == MicPermission::Denied {
            "Microphone not allowed".into()
        } else if !self.sources.iter().any(|s| s.heard_anything) {
            format!("No sound from {apps} yet")
        } else {
            "Listening".into()
        }
    }

    /// Someone is talking, as opposed to a try-out.
    pub fn hears_a_voice(&self) -> bool {
        self.settings.enabled && (self.speaker().is_some() || self.you.talking)
    }

    pub fn is_trying(&self) -> bool {
        self.now() < self.test_until
    }

    pub fn shut_down(&mut self) {
        for d in &mut self.players {
            d.restore();
        }
        self.save_rescue();
        log("quit");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listens_to_nobody_while_off() {
        let mut settings = Settings { apps: vec!["com.a".into()], ..Settings::default() };
        let chosen = vec![Target::App("com.a".into())];
        assert_eq!(targets(None, &settings), chosen);
        assert_eq!(targets(Some(&Target::Pid(5)), &settings), [Target::Pid(5)]);
        settings.enabled = false;
        assert_eq!(targets(None, &settings), []);
        assert_eq!(targets(Some(&Target::Pid(5)), &settings), []);
    }
}
