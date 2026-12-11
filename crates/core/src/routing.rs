use crate::protocol::{Probe, Service};
use uuid::Uuid;

pub const PROBE_TTL_MS: u64 = 15_000;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Auto,
    LanOnly,
    Offline,
    CloudOnly,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    pub mode: Mode,
    pub cloud_text: bool,
    pub lan_audio: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Lan,
    Cloud,
    Local,
}

#[derive(Default)]
struct Lane {
    streak: u8,
    failures: u8,
    cooling_until: u64,
    auth_blocked: bool,
}

#[derive(Default)]
pub struct Router {
    boot: Option<Uuid>,
    /// Observation timestamp and age reported at receipt.
    sample: Option<(u64, u64)>,
    last_observed: Option<u64>,
    lanes: [Lane; 3],
}

impl Router {
    pub fn observe(&mut self, now: u64, observed: u64, probe: Option<Probe>) {
        if observed > now || self.last_observed.is_some_and(|last| observed <= last) {
            return;
        }
        self.last_observed = Some(observed);
        let Some(probe) =
            probe.filter(|p| (now - observed).saturating_add(p.age_ms) <= PROBE_TTL_MS)
        else {
            self.sample = None;
            self.lanes.iter_mut().for_each(|x| x.streak = 0);
            return;
        };
        if self
            .sample
            .is_some_and(|(at, age)| observed.saturating_sub(at).saturating_add(age) > PROBE_TTL_MS)
        {
            self.lanes.iter_mut().for_each(|lane| lane.streak = 0);
        }
        if self.boot.is_some_and(|boot| boot != probe.boot) {
            for lane in &mut self.lanes {
                lane.streak = 0;
                lane.failures = lane.failures.max(1);
            }
        }
        self.boot = Some(probe.boot);
        self.sample = Some((observed, probe.age_ms));
        for (lane, ready) in self.lanes.iter_mut().zip(probe.ready) {
            lane.streak = if ready {
                lane.streak.saturating_add(1)
            } else {
                0
            };
        }
    }

    pub fn lan(&self, now: u64, service: Service) -> bool {
        let l = &self.lanes[service.index()];
        !l.auth_blocked
            && now >= l.cooling_until
            && l.streak >= if l.failures == 0 { 1 } else { 2 }
            && self
                .sample
                .is_some_and(|(at, age)| now.saturating_sub(at).saturating_add(age) <= PROBE_TTL_MS)
    }

    pub fn admitted(&mut self, now: u64) -> [bool; 3] {
        let ready = Service::ALL.map(|service| self.lan(now, service));
        for (lane, is_ready) in self.lanes.iter_mut().zip(ready) {
            if is_ready {
                lane.failures = 0;
            }
        }
        ready
    }

    pub fn reject(&mut self, now: u64, service: Service, authentication: bool) {
        let lane = &mut self.lanes[service.index()];
        let delay = (5_000_u64 << lane.failures.min(4)).min(60_000);
        lane.failures = lane.failures.saturating_add(1);
        lane.cooling_until = now.saturating_add(delay);
        lane.streak = 0;
        lane.auth_blocked |= authentication;
    }

    pub fn reconfigure(&mut self) {
        *self = Self::default();
    }
}

impl Policy {
    pub fn routes(self, service: Service, lan_ready: bool) -> [Option<Route>; 2] {
        let lan = lan_ready
            && self.mode != Mode::Offline
            && (service != Service::Asr || self.lan_audio)
            && (service != Service::Llm || self.mode != Mode::CloudOnly);
        let backup = match service {
            Service::Llm
                if self.cloud_text && matches!(self.mode, Mode::Auto | Mode::CloudOnly) =>
            {
                Some(Route::Cloud)
            }
            Service::Llm => None,
            _ => Some(Route::Local),
        };
        if lan {
            [Some(Route::Lan), backup]
        } else {
            [backup, None]
        }
    }
}
