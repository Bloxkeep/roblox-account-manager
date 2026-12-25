// WEAO's word on Roblox executors, through Bloxkeep's bot (services/DiscordBot/rust gateway/weao.rs, /weao): the
// Windows executors WEAO lists, each one's logo (kept on img.letanlex.id.vn) and whether it is updated for Roblox's
// newest build. Nothing is sent: a plain GET, cached a minute per Cloudflare location. The bot reads WEAO when WEAO
// posts an update and every half hour besides.
//
// The person's executor (Settings › Roblox › Executor) is shown with its state, says in Activity when it is updated or
// behind, and, with "Move on once … is updated", ends a hold on the old Roblox build as soon as it is updated for the
// new one. It never makes a hold last longer than the hold set.
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::Duration;

use bk_base::state::{ExecutorItem, ExecutorStatus};
use serde::Deserialize;

use super::App;
use crate::core::base::{Guid, Stamp};
use crate::core::models::stamp_min;
use crate::core::roblox_hold::{self, Hold};
use crate::core::{l, log, rt};

pub const WEAO_URL: &str = "https://bloxkeep-bot.bloxkeep-app.workers.dev/weao";
/// How often the bot is asked while an executor is picked (its answer changes once WEAO posts).
const LOOK_PICKED: Duration = Duration::from_secs(5 * 60);
/// Without one: only the list the picker shows.
const LOOK_LIST: Duration = Duration::from_secs(60 * 60);
/// After a failed ask.
const LOOK_AGAIN: Duration = Duration::from_secs(2 * 60);

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Weao {
    pub roblox: WeaoRoblox,
    pub executors: Vec<WeaoExecutor>,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WeaoRoblox {
    pub version: String,
    /// Roblox's live Windows build as WEAO knows it ("version-…").
    pub build: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct WeaoExecutor {
    pub name: String,
    pub logo: Option<String>,
    /// WEAO says it is updated for Roblox's live build.
    pub updated: bool,
    /// The Roblox build it was last updated for ("version-…").
    pub build: Option<String>,
    /// When it was last updated (milliseconds since 1970).
    pub at: Option<i64>,
    pub sunc: Option<u32>,
    pub detected: bool,
    pub free: bool,
}

impl WeaoExecutor {
    /// Whether it is updated for the Roblox build `folder` ("version-…"): its own build is that one, or WEAO says it is
    /// updated and WEAO's live build is that one.
    pub fn ready_for(&self, folder: &str, live: &str) -> bool {
        match self.build.as_deref().filter(|b| !b.is_empty()) {
            Some(b) => b.eq_ignore_ascii_case(folder) && (self.updated || !b.eq_ignore_ascii_case(live)),
            None => self.updated && live.eq_ignore_ascii_case(folder),
        }
    }
}

/// The executor's state last said in Activity: (executor, the Roblox build it was looked at for, updated for it).
type Said = (String, String, bool);

#[derive(Default)]
pub struct WeaoState {
    next_look: Cell<Option<Stamp>>,
    looking: Cell<bool>,
    pub read: RefCell<Option<Weao>>,
    said: RefCell<Option<Said>>,
    /// New windows were on the old build at the last tick (a hold ending by its time is said once).
    held: Cell<Option<bool>>,
}

pub fn weao_test_url() -> Option<String> {
    std::env::var("BLOXKEEP_WEAO_URL").ok().filter(|u| !u.is_empty())
}

static WEAO_HTTP: LazyLock<ureq::Agent> = LazyLock::new(|| crate::net::builder().redirects(0).timeout(Duration::from_secs(20)).build());

fn get_weao(url: &str) -> Result<Option<Weao>, String> {
    #[derive(Deserialize)]
    struct Answer {
        weao: Option<Weao>,
    }
    match WEAO_HTTP.get(url).call() {
        Ok(res) if (200..300).contains(&res.status()) => {
            let text = res.into_string().map_err(|e| e.to_string())?;
            serde_json::from_str::<Answer>(&text).map(|a| a.weao).map_err(|e| e.to_string())
        }
        Ok(res) => Err(format!("HTTP {}", res.status())),
        Err(e) => Err(e.to_string()),
    }
}

impl App {
    /// The executor picked in Settings (WEAO's name; empty: none), and whether a hold moves on once it is updated.
    pub fn executor_picked(&self) -> (String, bool) {
        self.controller
            .vault
            .borrow()
            .as_ref()
            .map(|v| {
                // One look at the vault's data: two in one expression would wait on the first (still held) for good.
                let data = v.data();
                (data.settings.executor.clone(), data.settings.executor_waits)
            })
            .unwrap_or_default()
    }

    /// WEAO's entry for the executor picked.
    fn picked_entry(&self) -> Option<WeaoExecutor> {
        let (name, _) = self.executor_picked();
        if name.is_empty() {
            return None;
        }
        self.weao.read.borrow().as_ref()?.executors.iter().find(|e| e.name.eq_ignore_ascii_case(&name)).cloned()
    }

    /// WEAO's live build ("version-…"), as read last.
    fn weao_live(&self) -> String {
        self.weao.read.borrow().as_ref().map(|w| w.roblox.build.clone()).unwrap_or_default()
    }

    /// Whether the executor picked is updated for the hold's new build, with "Move on once … is updated" on.
    pub fn executor_ready(&self, h: &Hold) -> bool {
        let (name, waits) = self.executor_picked();
        if !waits || name.is_empty() {
            return false;
        }
        // Not read yet since the start: as it was when last read.
        if self.weao.read.borrow().is_none() {
            return h.executor.as_deref().is_some_and(|e| e.eq_ignore_ascii_case(&name));
        }
        self.picked_entry().is_some_and(|e| e.ready_for(&h.new_folder, &self.weao_live()))
    }

    /// Keeps with the hold whether the executor picked is updated for its new build, for the next start.
    fn keep_executor_ready(&self) {
        // (Locked, no executor is known; before the first read, nothing about it.)
        if self.executor_picked().0.is_empty() || self.weao.read.borrow().is_none() {
            return;
        }
        let Some(h) = self.roblox_hold() else { return };
        let ready = self.picked_entry().filter(|e| e.ready_for(&h.new_folder, &self.weao_live())).map(|e| e.name);
        if h.executor != ready {
            self.set_roblox_hold(Some(Hold { executor: ready, ..h }));
        }
    }

    /// The hold's hours for this hold: none once the executor waited for is updated for its new build.
    pub fn held_hours(&self, h: &Hold) -> u32 {
        if self.executor_ready(h) { 0 } else { self.hold_hours() }
    }

    /// The executor a hold on the old build waits for (shown under the hold), while it isn't updated.
    pub fn hold_waits_for(&self, h: &Hold) -> Option<String> {
        let (name, waits) = self.executor_picked();
        (waits && !name.is_empty() && h.pick.is_none() && !self.executor_ready(h)).then(|| self.picked_entry().map_or(name, |e| e.name))
    }

    /// The picker's list and the picked executor's state, for Settings.
    pub fn executor_info(&self) -> (Vec<ExecutorItem>, Option<ExecutorStatus>) {
        let read = self.weao.read.borrow();
        let Some(w) = read.as_ref() else {
            return (Vec::new(), None);
        };
        let items = w.executors.iter().map(|e| ExecutorItem { name: e.name.clone(), logo: e.logo.clone().unwrap_or_default() }).collect();
        // Updated for the build new windows move to: the hold's new one, else Roblox's live one here, else WEAO's.
        let target = self
            .roblox_hold()
            .filter(|h| !h.over(roblox_hold::now()))
            .map(|h| h.new_folder)
            .or_else(|| self.updates.latest_roblox.borrow().as_ref().map(|l| l.folder.clone()))
            .unwrap_or_else(|| w.roblox.build.clone());
        let status = self.picked_entry().map(|e| ExecutorStatus {
            name: e.name.clone(),
            logo: e.logo.clone().unwrap_or_default(),
            updated: e.ready_for(&target, &w.roblox.build),
            for_version: e.build.as_deref().map(|b| self.version_of_build(b, w)).unwrap_or_default(),
            at: e.at.map(|ms| ms / 1000),
            sunc: e.sunc,
            detected: e.detected,
            free: e.free,
        });
        (items, status)
    }

    /// Roblox's number for a build folder: WEAO's live one, else one this PC saw.
    fn version_of_build(&self, folder: &str, w: &Weao) -> String {
        if folder.eq_ignore_ascii_case(&w.roblox.build) {
            return w.roblox.version.clone();
        }
        if let Some(h) = self.roblox_hold() {
            if folder.eq_ignore_ascii_case(&h.old_folder) {
                return h.old_version;
            }
            if folder.eq_ignore_ascii_case(&h.new_folder) {
                return h.new_version;
            }
        }
        crate::core::prefs::lock().roblox_history.iter().rev().find(|s| s.folder.eq_ignore_ascii_case(folder)).map(|s| s.version.clone()).unwrap_or_default()
    }

    /// Every process tick: asks the bot when due, and says a hold that ended by its time while the executor waited for
    /// still isn't updated.
    pub fn tick_weao(self: &Rc<Self>, now: Stamp) {
        self.keep_executor_ready();
        self.notice_hold_end();
        let supported = self.updates.updater.borrow().supported();
        if self.weao.looking.get() || self.weao.next_look.get().is_some_and(|at| now < at) || !(supported || weao_test_url().is_some()) {
            return;
        }
        let picked = !self.executor_picked().0.is_empty();
        self.weao.next_look.set(Some(now.plus_secs(if picked { LOOK_PICKED } else { LOOK_LIST }.as_secs_f64())));
        let app = self.clone();
        rt::spawn(async move { app.look_at_weao().await });
    }

    pub async fn look_at_weao(self: &Rc<Self>) {
        let _looking = crate::core::base::Busy::set(&self.weao.looking);
        let url = weao_test_url().unwrap_or_else(|| WEAO_URL.to_string());
        match rt::blocking(move || get_weao(&url)).await {
            Ok(Some(w)) => {
                let before = self.roblox_hold().map(|h| h.on_old(self.held_hours(&h), roblox_hold::now()));
                *self.weao.read.borrow_mut() = Some(w);
                self.say_executor();
                let after = self.roblox_hold().map(|h| h.on_old(self.held_hours(&h), roblox_hold::now()));
                if before != after {
                    // The executor waited for is updated: new windows move to the new build now.
                    self.note_held();
                    self.weao.held.set(after);
                    self.controller.installs_read_at.set(stamp_min());
                }
                self.push_state();
            }
            Ok(None) => {}
            Err(e) => {
                log::note(&format!("WEAO: Bloxkeep's bot couldn't be asked ({e}); asked again in 2 minutes."));
                self.weao.next_look.set(Some(Stamp::utc_now().plus_secs(LOOK_AGAIN.as_secs_f64())));
            }
        }
    }

    /// Says in Activity when the executor picked became updated for the build new windows move to, or when Roblox
    /// updated and it isn't yet. The first read (and a new pick) is only taken note of.
    fn say_executor(&self) {
        let (name, waits) = self.executor_picked();
        let Some(e) = self.picked_entry() else {
            *self.weao.said.borrow_mut() = None;
            return;
        };
        let live = self.weao_live();
        let hold = self.roblox_hold().filter(|h| !h.over(roblox_hold::now()));
        let target = hold.as_ref().map(|h| h.new_folder.clone()).unwrap_or_else(|| live.clone());
        if target.is_empty() {
            return;
        }
        let ready = e.ready_for(&target, &live);
        let now: Said = (name.to_lowercase(), target.to_lowercase(), ready);
        let before = self.weao.said.replace(Some(now.clone()));
        let Some(before) = before.filter(|b| b.0 == now.0) else {
            return;
        };
        let version = self.weao.read.borrow().as_ref().map(|w| self.version_of_build(&target, w)).unwrap_or_default();
        let on_old = hold.as_ref().is_some_and(|h| h.on_old(self.hold_hours(), roblox_hold::now()));
        if before.1 != now.1 && !ready {
            let text = match hold.as_ref().filter(|_| on_old) {
                Some(h) => l::f("Roblox {0} is out and {1} isn't updated for it yet: new windows stay on {2}.", &[&version, &e.name, &h.old_version]),
                None => l::f("Roblox {0} is out and {1} isn't updated for it yet.", &[&version, &e.name]),
            };
            log::note(&format!("WEAO: {} isn't updated for Roblox {version} ({target}).", e.name));
            self.note_activity_by("executorBehind", Guid::nil(), None, None, None, Some(&text), Some("warn"), Some(&e.name));
        } else if ready && (!before.2 || before.1 != now.1) {
            let text = if waits && on_old && hold.as_ref().is_some_and(|h| h.pick.is_none()) {
                l::f("{0} is updated for Roblox {1}: new windows move to the new build.", &[&e.name, &version])
            } else {
                l::f("{0} is updated for Roblox {1}.", &[&e.name, &version])
            };
            log::note(&format!("WEAO: {} is updated for Roblox {version} ({target}).", e.name));
            self.toast(&text, "ok");
            self.note_activity_by("executorUpdated", Guid::nil(), None, None, None, Some(&text), Some("ok"), Some(&e.name));
        }
    }

    /// A hold that ends by its time while the executor waited for still isn't updated: new windows go to the new build
    /// anyway (the hold never lasts longer), said once.
    fn notice_hold_end(&self) {
        let Some(h) = self.roblox_hold() else {
            self.weao.held.set(None);
            return;
        };
        let on_old = h.on_old(self.held_hours(&h), roblox_hold::now());
        let before = self.weao.held.replace(Some(on_old));
        if before != Some(true) || on_old {
            return;
        }
        self.note_held();
        self.controller.installs_read_at.set(stamp_min());
        if let Some(waited) = self.hold_waits_for(&h) {
            let text = l::f("The hold ended and {0} still isn't updated for Roblox {1}: new windows open on it anyway.", &[&waited, &h.new_version]);
            log::note(&format!("WEAO: the hold of {} ended; {waited} isn't updated for {}.", h.old_version, h.new_version));
            self.note_activity_by("executorBehind", Guid::nil(), None, None, None, Some(&text), Some("warn"), Some(&waited));
        }
        self.push_state();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exe(updated: bool, build: Option<&str>) -> WeaoExecutor {
        WeaoExecutor { name: "Wave".into(), updated, build: build.map(str::to_string), ..WeaoExecutor::default() }
    }

    #[test]
    fn tells_updated_for_a_build() {
        // Its own build named: that build only (WEAO's flag says whether it is the live one).
        assert!(exe(true, Some("version-new")).ready_for("version-new", "version-new"));
        assert!(!exe(false, Some("version-new")).ready_for("version-new", "version-new"));
        assert!(!exe(true, Some("version-old")).ready_for("version-new", "version-new"));
        // Updated for a build WEAO no longer calls live (another channel's newer build): still that build.
        assert!(exe(false, Some("version-new")).ready_for("version-new", "version-newer"));
        // No build named: WEAO's flag, for its live build only.
        assert!(exe(true, None).ready_for("version-new", "version-new"));
        assert!(!exe(true, None).ready_for("version-new", "version-other"));
        // Case doesn't matter.
        assert!(exe(true, Some("Version-ABC")).ready_for("version-abc", "version-abc"));
    }

    #[test]
    fn reads_the_bots_answer() {
        let text = r#"{"weao":{"at":1,"roblox":{"version":"0.751.0.7511594","build":"version-43c2aca1168645f1","at":1},
            "executors":[{"name":"Volt","logo":"https://img.letanlex.id.vn/exe/a.png","updated":true,"build":"version-43c2aca1168645f1",
            "version":"1.4.1.1","at":1797567540000,"sunc":100,"detected":true,"free":false,"issues":false,"banwave":false},
            {"name":"Serotonin","logo":null,"updated":false,"build":null,"sunc":null}]}}"#;
        #[derive(Deserialize)]
        struct Answer {
            weao: Option<Weao>,
        }
        let w = serde_json::from_str::<Answer>(text).unwrap().weao.unwrap();
        assert_eq!(w.roblox.build, "version-43c2aca1168645f1");
        assert_eq!(w.executors.len(), 2);
        assert_eq!(w.executors[0].sunc, Some(100));
        assert!(w.executors[0].detected);
        assert_eq!(w.executors[1].logo, None);
        assert_eq!(serde_json::from_str::<Answer>(r#"{"weao":null}"#).unwrap().weao.is_none(), true);
    }
}
