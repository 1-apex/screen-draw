//! Damped springs: motion that can be redirected mid-flight without a visible jump.

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    /// `bounce` 0 settles without overshoot; values towards 1 overshoot more.
    pub fn new(value: f32, stiffness: f32, bounce: f32) -> Self {
        Self {
            value,
            target: value,
            velocity: 0.0,
            stiffness,
            damping: 2.0 * stiffness.sqrt() * (1.0 - bounce),
        }
    }

    pub fn to(&mut self, target: f32) {
        self.target = target;
    }

    /// Advance by `dt` seconds. Returns true while still moving.
    pub fn step(&mut self, dt: f32) -> bool {
        let steps = (dt * 240.0).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            let force = (self.target - self.value) * self.stiffness - self.velocity * self.damping;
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
        for bounce in [0.0, 0.3, 0.6] {
            let mut s = Spring::new(0.0, 300.0, bounce);
            s.to(1.0);
            let frames = (0..600).take_while(|_| s.step(1.0 / 60.0)).count();
            assert!(frames < 180, "bounce {bounce}: still moving after 3 s");
            assert_eq!(s.value, 1.0);
        }
    }

    #[test]
    fn a_long_frame_does_not_blow_up() {
        let mut s = Spring::new(0.0, 600.0, 0.3);
        s.to(1.0);
        s.step(0.5);
        assert!((0.0..2.0).contains(&s.value));
    }
}
