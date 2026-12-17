//! The choices in the menu, kept in macOS user defaults.

use objc2_foundation::{NSArray, NSString, NSUserDefaults};

use crate::apps::CLAUDE;

/// How loud the music stays while someone speaks, as a share of its volume.
pub const LEVELS: [isize; 5] = [0, 20, 40, 60, 80];

pub fn level_name(level: isize) -> String {
    if level == 0 { "Silent".into() } else { format!("{level}%") }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub enabled: bool,
    pub while_i_talk: bool,
    pub level: isize,
    /// Bundle IDs of the apps to listen to.
    pub apps: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { enabled: true, while_i_talk: true, level: 60, apps: vec![CLAUDE.into()] }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(&NSUserDefaults::standardUserDefaults())
    }

    pub fn save(&self) {
        self.save_to(&NSUserDefaults::standardUserDefaults());
    }

    fn load_from(store: &NSUserDefaults) -> Self {
        let saved = |key: &str| {
            let key = NSString::from_str(key);
            store.objectForKey(&key).map(|_| store.integerForKey(&key))
        };
        let apps = store.stringArrayForKey(&NSString::from_str("apps"));
        let default = Settings::default();
        Settings {
            enabled: saved("enabled").map_or(default.enabled, |v| v != 0),
            while_i_talk: saved("whileITalk").map_or(default.while_i_talk, |v| v != 0),
            level: saved("level").filter(|v| LEVELS.contains(v)).unwrap_or(default.level),
            apps: apps.map_or(default.apps, |a| a.iter().map(|id| id.to_string()).collect()),
        }
    }

    fn save_to(&self, store: &NSUserDefaults) {
        store.setBool_forKey(self.enabled, &NSString::from_str("enabled"));
        store.setBool_forKey(self.while_i_talk, &NSString::from_str("whileITalk"));
        store.setInteger_forKey(self.level, &NSString::from_str("level"));
        let apps: Vec<_> = self.apps.iter().map(|id| NSString::from_str(id)).collect();
        let apps = NSArray::from_retained_slice(&apps);
        unsafe { store.setObject_forKey(Some(&apps), &NSString::from_str("apps")) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2::AllocAnyThread;

    #[test]
    fn survives_a_restart_and_rejects_odd_levels() {
        let name = NSString::from_str("io.github.chefcontrol.undertone.tests");
        let store =
            NSUserDefaults::initWithSuiteName(NSUserDefaults::alloc(), Some(&name)).unwrap();
        store.removePersistentDomainForName(&name);
        assert_eq!(Settings::load_from(&store), Settings::default());

        for apps in [vec!["com.a".into(), "com.b".into()], vec![]] {
            let mine = Settings { enabled: false, while_i_talk: false, level: 20, apps };
            mine.save_to(&store);
            assert_eq!(Settings::load_from(&store), mine);
        }

        store.setInteger_forKey(250, &NSString::from_str("level"));
        assert_eq!(Settings::load_from(&store).level, 60);
        store.removePersistentDomainForName(&name);
    }
}
