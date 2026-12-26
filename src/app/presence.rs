//! Decides what Ourania shows on the user's Discord profile.

use std::sync::mpsc::Sender;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::*;
use crate::discord::{self, Activity};

const IDLE: Duration = Duration::from_secs(10 * 60);

pub struct Presence {
    /// Exists since the user turned it on for the first time.
    link: Option<Sender<Option<Activity>>>,
    sent: Option<Activity>,
    /// The last key or click.
    seen: Instant,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}

impl Presence {
    pub fn new(cx: &mut Context<Ourania>) -> Self {
        // Nothing else draws the window while the user is away.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(30)).await;
                if this.update(cx, |this, cx| if this.presence.sent.is_some() { cx.notify() }).is_err() {
                    return;
                }
            }
        })
        .detach();
        Self { link: None, sent: None, seen: Instant::now() }
    }

    pub fn seen(&mut self) {
        self.seen = Instant::now();
    }
}

impl Ourania {
    /// What other people see while this is turned on.
    pub fn activity(&self) -> Activity {
        let flag = |key| self.settings.flag(key);
        let tab = self.tabs.get(self.active);
        let about = match tab {
            None => "Looking for a file".into(),
            Some(tab) if flag("discord.file_name") => format!("Editing {}", tab.name),
            Some(tab) if tab.menu.is_some() => "Editing a DeluxeMenus menu".into(),
            Some(tab) => match tab.path.extension().and_then(|e| e.to_str()).unwrap_or_default() {
                "yml" | "yaml" => "Editing a YAML file".into(),
                "json" => "Editing a JSON file".into(),
                "toml" => "Editing a TOML file".into(),
                _ => "Editing a file".into(),
            },
        };
        let folder = self.root.as_ref().filter(|_| flag("discord.folder_name")).and_then(|r| r.file_name());
        Activity {
            about,
            folder: folder.map(|name| format!("In {}", name.to_string_lossy())),
            since: tab.filter(|_| flag("discord.time")).map(|t| t.since),
        }
    }

    /// Passes a change on to Discord.
    pub fn tell_discord(&mut self) {
        let away = self.settings.flag("discord.hide_idle") && self.presence.seen.elapsed() > IDLE;
        let want = (self.settings.flag("discord.show") && !away).then(|| self.activity());
        // A test must not show up on anybody's profile.
        if want == self.presence.sent || cfg!(feature = "driver") {
            return;
        }
        self.presence.link.get_or_insert_with(discord::start).send(want.clone()).ok();
        self.presence.sent = want;
    }
}
