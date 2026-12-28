//! Prediction controls affect local presentation only. The outgoing input
//! schedule and the snapshots used as delta bases must stay unchanged.
use anyhow::{Result, bail, ensure};

macro_rules! options {
    ($($name:ident, $default:expr, $max:expr;)+) => {
        #[derive(Debug,Clone,Copy,PartialEq,Eq)]
        pub struct PredictionOptions {pub(crate) weapons:bool,$(pub(super) $name:i32,)+}
        impl Default for PredictionOptions {
            fn default()->Self {Self{weapons:true,$($name:$default,)+}}
        }
        impl PredictionOptions {
            pub const NAMES:&'static [&'static str]=&[$(stringify!($name),)+];
            pub fn max(name:&str)->Option<u16> {
                match name {$(stringify!($name)=>Some($max),)+_=>None}
            }
            pub fn get(&self, name:&str)->Option<i32> {
                match name {$(stringify!($name)=>Some(self.$name),)+_=>None}
            }
            pub fn set(&mut self, name:&str, v:i32)->Result<()> {
                let (field,max)=match name {
                    $(stringify!($name)=>(&mut self.$name,$max),)+
                    _=>bail!("unknown prediction setting"),
                };
                let min=i32::from(name=="cl_prediction_margin");
                ensure!((min..=max).contains(&v),"{name} {min}–{max}");
                *field=v;
                Ok(())
            }
        }
    };
}
options! {
    cl_predict,1,1;
    cl_predict_events,1,1;
    cl_predict_dummy,1,1;
    cl_prediction_margin,10,300;
    cl_predict_freeze,1,2;
    cl_antiping,1,1;
    cl_antiping_smooth,0,1;
    cl_antiping_players,1,3;
    cl_antiping_limit,0,500;
    cl_antiping_percent,100,100;
    cl_antiping_grenade,1,1;
    cl_antiping_gunfire,1,1;
}
impl PredictionOptions {
    /// Match CClient::GetPredictionTick. Apply the fixed delay in preference
    /// to the percentage and always keep at least one predicted game tick.
    pub(super) fn peer_ticks(self, ticks: i32) -> i32 {
        if ticks <= 0 {
            return 0;
        }
        let delay = if self.cl_antiping_limit != 0 {
            self.cl_antiping_limit / 20
        } else {
            ticks * (100 - self.cl_antiping_percent) / 100
        };
        (ticks - delay).max(1)
    }
    pub(crate) fn margin(self) -> i32 {
        self.cl_prediction_margin
    }
    pub(crate) fn with_server_margin(mut self, sync_weapon_input: bool) -> Self {
        if !sync_weapon_input {
            self.cl_prediction_margin = 10;
        }
        self
    }
    pub(crate) fn latency_ticks(self) -> i32 {
        50 + self.margin() / 20
    }
    pub(crate) fn prediction_steps(self, lead: i32) -> i32 {
        // CClient calls OnPredict only strictly inside MaxLatencyTicks.
        if (1..self.latency_ticks()).contains(&lead) {
            lead
        } else {
            0
        }
    }
    pub(crate) fn smooth(self) -> bool {
        self.players() != 0 && self.cl_antiping_smooth != 0
    }
    pub(crate) fn gunfire(self) -> bool {
        self.antiping() && self.cl_antiping_grenade != 0 && self.cl_antiping_gunfire != 0
    }
    pub(crate) fn events(self) -> bool {
        self.cl_predict_events != 0
    }
    pub(crate) fn enabled(self) -> bool {
        self.cl_predict != 0
    }
    pub(crate) fn dummy(self) -> bool {
        // The second local player's inputs are known even without AntiPing.
        self.enabled() && self.cl_predict_dummy != 0
    }
    pub(crate) fn antiping(self) -> bool {
        self.enabled() && self.cl_antiping != 0
    }
    pub(crate) fn players(self) -> i32 {
        if self.antiping() {
            self.cl_antiping_players
        } else {
            0
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn prediction_window_requires_server_support_for_extra_margin() {
        let mut options = PredictionOptions::default();
        options.set("cl_prediction_margin", 300).unwrap();
        for (sync, max) in [(false, 49), (true, 64)] {
            let effective = options.with_server_margin(sync);
            assert_eq!(effective.prediction_steps(-1), 0);
            assert_eq!(effective.prediction_steps(max), max);
            assert_eq!(effective.prediction_steps(max + 1), 0);
        }
    }
    #[test]
    fn bounded_prediction_delay() -> Result<()> {
        let mut s = PredictionOptions::default();
        for (percent, ticks) in [(0, 1), (50, 4), (75, 6), (100, 7)] {
            s.set("cl_antiping_percent", percent)?;
            assert_eq!(s.peer_ticks(7), ticks);
        }
        s.set("cl_antiping_limit", 39)?;
        assert_eq!(s.peer_ticks(7), 6);
        s.set("cl_antiping_limit", 500)?;
        assert_eq!(s.peer_ticks(7), 1);
        assert_eq!(s.peer_ticks(0), 0);
        assert!(s.set("cl_antiping_limit", 501).is_err());
        assert_eq!(s.get("cl_antiping_limit"), Some(500));
        s.set("cl_predict", 0)?;
        assert!(!s.antiping());
        assert_eq!(s.players(), 0);
        Ok(())
    }
}
