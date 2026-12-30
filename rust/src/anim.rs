//! Damped springs: motion that can be redirected mid-flight without a visible jump.

/// The motion that everything shares: quick, with a slight overshoot.
const STIFFNESS: f32 = 420.0;
const DAMPING: f32 = 28.0;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, target: value, velocity: 0.0 }
    }

    /// Be there at once.
    pub fn jump(&mut self, value: f32) {
        (self.value, self.target, self.velocity) = (value, value, 0.0);
    }

    pub fn to(&mut self, target: f32) {
        self.target = target;
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        let steps = (dt * 240.0).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let force = (self.target - self.value) * STIFFNESS - self.velocity * DAMPING;
            self.velocity += force * h;
            self.value += self.velocity * h;
        }
        if (self.target - self.value).abs() < 0.002 && self.velocity.abs() < 0.02 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settles_exactly_on_the_target_and_reports_it() {
        let mut s = Spring::new(0.0);
        s.to(1.0);
        let mut highest = 0.0f32;
        let frames = (0..600).take_while(|_| {
            let moving = s.step(1.0 / 60.0);
            highest = highest.max(s.value);
            moving
        });
        assert!(frames.count() < 60, "still moving after a second");
        assert_eq!(s.value, 1.0);
        assert!((1.01..1.2).contains(&highest), "a slight overshoot, not {highest}");
    }

    #[test]
    fn a_long_frame_does_not_blow_up() {
        let mut s = Spring::new(0.0);
        s.to(1.0);
        s.step(0.5);
        assert!((0.0..2.0).contains(&s.value));
    }
}
