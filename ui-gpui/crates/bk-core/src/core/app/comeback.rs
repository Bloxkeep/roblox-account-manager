// An account on its way back to its game with no window of its own: waiting its turn (`rejoin_queue`), being opened
// (`rejoin_in_flight`), or waiting for Roblox's human check to let it in (`check_waits`). Whoever closes an account, asks
// whether it is coming back, or saves what waits does it here, so none of the three is left out.
use super::App;
use crate::core::base::Guid;

/// What a comeback called off was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CalledOff {
    pub queued: usize,
    pub under_way: bool,
    pub waiting: bool,
}

impl CalledOff {
    pub fn any(&self) -> bool {
        self.queued > 0 || self.under_way || self.waiting
    }
}

impl std::fmt::Display for CalledOff {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "queued-removed={} rejoin-interrupted={} check-wait-ended={}", self.queued, self.under_way, self.waiting)
    }
}

impl App {
    /// In line to be opened again, or being opened now.
    pub fn rejoin_pending(&self, id: Guid) -> bool {
        self.controller.rejoin_queue.borrow().iter().any(|r| r.account_id == id)
            || self.rejoin.rejoin_in_flight.borrow().as_ref().is_some_and(|r| r.account_id == id)
    }

    /// Coming back in any way, one held by Roblox's human check included.
    pub fn coming_back(&self, id: Guid) -> bool {
        self.rejoin_pending(id) || self.rejoin.check_waits.borrow().contains_key(&id)
    }

    /// Every account coming back, with the preset that opened it.
    pub fn comebacks(&self) -> Vec<(Guid, Option<Guid>)> {
        let mut all: Vec<(Guid, Option<Guid>)> = self.controller.rejoin_queue.borrow().iter().map(|r| (r.account_id, r.preset_id)).collect();
        all.extend(self.rejoin.rejoin_in_flight.borrow().as_ref().map(|r| (r.account_id, r.preset_id)));
        all.extend(self.rejoin.check_waits.borrow().iter().map(|(id, w)| (*id, w.preset_id)));
        all
    }

    /// Closed for good (by the person, a preset's Close, a schedule's stop, its account deleted): nothing opens it again,
    /// and a client opened later counts its drops from one.
    pub fn cancel_comeback(&self, id: Guid) -> CalledOff {
        self.controller.rejoins_in_a_row.borrow_mut().remove(&id);
        let queued = {
            let mut queue = self.controller.rejoin_queue.borrow_mut();
            let before = queue.len();
            queue.retain(|r| r.account_id != id);
            before - queue.len()
        };
        self.rejoin.update_held_told.borrow_mut().remove(&id);
        CalledOff { queued, under_way: self.cancel_rejoin_under_way(id), waiting: self.rejoin.check_waits.borrow_mut().remove(&id).is_some() }
    }

    /// Close all, or the vault locked.
    pub fn cancel_all_comebacks(&self) {
        if let Some(under_way) = self.controller.rejoin_cts.borrow().as_ref() {
            under_way.cancel();
        }
        self.controller.rejoin_queue.borrow_mut().clear();
        self.controller.rejoins_in_a_row.borrow_mut().clear();
        self.rejoin.update_held_told.borrow_mut().clear();
        self.rejoin.check_waits.borrow_mut().clear();
    }
}
