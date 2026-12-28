use std::time::{Duration, Instant};

struct Clock {
    next: Instant,
    hz: i32,
}

impl Clock {
    fn set(&mut self, now: Instant, hz: i32) {
        if self.hz != hz {
            self.next = now;
            self.hz = hz;
        }
    }

    fn advance(&mut self, now: Instant) -> bool {
        if now < self.next {
            return false;
        }
        if self.hz > 0 {
            // Preserve phase across late wakeups, discard old backlog.
            self.next = (self.next + Duration::from_secs(1) / self.hz as u32).max(now);
        }
        true
    }
}

pub(super) struct Pacing {
    client: Clock,
    graphics: Clock,
    now: Instant,
}

impl Pacing {
    pub fn new(now: Instant) -> Self {
        Self {
            client: Clock { next: now, hz: 0 },
            graphics: Clock { next: now, hz: 0 },
            now,
        }
    }

    pub fn update(&mut self, now: Instant, client: i32, graphics: i32) -> bool {
        self.now = now;
        self.client.set(now, client);
        let separate = client == 0 || graphics < client;
        self.graphics.set(now, if separate { graphics } else { 0 });
        self.client.advance(now)
    }

    // Called only when a frame can actually be built.
    pub fn render(&mut self, now: Instant, update: bool) -> bool {
        if self.graphics.hz == 0 {
            update
        } else {
            self.graphics.advance(now)
        }
    }

    pub fn wake(&self) -> Instant {
        // An overdue frame skipped by a busy backend must not cause a spin.
        if self.graphics.hz != 0 && self.graphics.next > self.now {
            self.client.next.min(self.graphics.next)
        } else {
            self.client.next
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn separate_grids_and_no_menu_cap() {
        for (client, graphics, expected) in
            [(144, 30, 30), (60, 144, 60), (144, 0, 144), (30, 30, 30)]
        {
            let start = Instant::now();
            let mut p = Pacing::new(start);
            let mut counts = (0, 0);
            while p.wake() < start + Duration::from_millis(999) {
                let now = p.wake();
                let update = p.update(now, client, graphics);
                counts.0 += i32::from(update);
                counts.1 += i32::from(p.render(now, update));
                assert!(p.wake() > now);
            }
            assert_eq!(counts, (client, expected));
        }
    }

    #[test]
    fn unlimited_updates_and_live_rate_switch() {
        let now = Instant::now();
        let mut p = Pacing::new(now);
        assert!(p.update(now, 0, 30));
        assert!(p.render(now, true));
        assert!(p.update(now, 0, 30));
        assert!(!p.render(now, true));
        assert!(p.update(now, 0, 0));
        assert!(p.render(now, true));
        assert!(p.update(now, 10, 30));
        assert!(p.render(now, true));
        assert_eq!(p.wake(), now + Duration::from_millis(100));
    }

    #[test]
    fn network_polls_do_not_advance_the_grids() {
        let start = Instant::now();
        let mut p = Pacing::new(start);
        assert!(p.update(start, 50, 20));
        assert!(p.render(start, true));
        for ms in [4, 8, 12, 16] {
            let now = start + Duration::from_millis(ms);
            assert!(!p.update(now, 50, 20));
            assert!(!p.render(now, false));
            assert_eq!(p.wake(), start + Duration::from_millis(20));
        }
        let resume = start + Duration::from_secs(30);
        assert!(p.update(resume, 50, 20));
        assert!(p.render(resume, true));
        assert!(p.update(resume, 50, 20));
        assert!(p.render(resume, true));
        assert_eq!(p.wake(), resume + Duration::from_millis(20));
    }

    #[test]
    fn busy_renderer_and_late_wake_keep_phase() {
        let now = Instant::now();
        let mut p = Pacing::new(now);
        assert!(p.update(now, 100, 40));
        assert_eq!(p.wake(), now + Duration::from_millis(10));
        let late = now + Duration::from_millis(12);
        assert!(p.update(late, 100, 40));
        assert!(p.render(late, true));
        assert_eq!(p.wake(), now + Duration::from_millis(20));
        assert!(p.update(p.wake(), 100, 40));
        assert_eq!(p.wake(), now + Duration::from_millis(25));
        let frame = p.wake();
        assert!(!p.update(frame, 100, 40));
        assert!(p.render(frame, false));
        assert_eq!(p.wake(), now + Duration::from_millis(30));
    }
}
