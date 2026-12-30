/// Physics-based critically-damped and underdamped spring engine inspired by iOS CASpringAnimation.
/// Supports velocity preservation on gesture interruption and clamped sub-stepping for stability.
#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    pub velocity: f32,
    pub stiffness: f32,
    pub damping: f32,
    pub mass: f32,
}

impl Spring {
    pub fn new(initial: f32, stiffness: f32, damping: f32) -> Self {
        Self {
            value: initial,
            target: initial,
            velocity: 0.0,
            stiffness,
            damping,
            mass: 1.0,
        }
    }

    pub fn set_params(&mut self, stiffness: f32, damping: f32) {
        self.stiffness = stiffness.max(10.0);
        self.damping = damping.max(1.0);
    }

    pub fn snap_to(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    pub fn impulse(&mut self, velocity: f32) {
        self.velocity += velocity;
    }

    /// Advance the spring by `dt` seconds using fixed sub-steps (`<= 1/240s`).
    /// Returns `true` if still animating, `false` once settled.
    pub fn step(&mut self, dt: f32, reduced_motion: bool) -> bool {
        if reduced_motion {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        let mut remaining = dt.clamp(0.0, 0.1);
        let max_substep = 1.0 / 240.0;
        while remaining > 0.0 {
            let h = remaining.min(max_substep);
            let displacement = self.value - self.target;
            let force = -self.stiffness * displacement - self.damping * self.velocity;
            let accel = force / self.mass;
            self.velocity += accel * h;
            self.value += self.velocity * h;
            remaining -= h;
        }

        if self.is_settled() {
            self.value = self.target;
            self.velocity = 0.0;
            false
        } else {
            true
        }
    }

    pub fn is_settled(&self) -> bool {
        (self.value - self.target).abs() < 0.001 && self.velocity.abs() < 0.004
    }
}

/// Apply iOS-style logarithmic rubber-band resistance beyond `[0.0, 1.0]`.
/// Returns `(clamped_value, overshoot_amount)` where `overshoot_amount` is signed
/// (`< 0` stretched past bottom/min, `> 0` stretched past top/max).
pub fn rubber_band_value(raw: f32, strength: f32) -> (f32, f32) {
    if raw < 0.0 {
        let excess = -raw;
        let stretched = -(1.0 - (1.0 / (1.0 + excess * strength)));
        (0.0, stretched.clamp(-0.18, 0.0))
    } else if raw > 1.0 {
        let excess = raw - 1.0;
        let stretched = 1.0 - (1.0 / (1.0 + excess * strength));
        (1.0, stretched.clamp(0.0, 0.18))
    } else {
        (raw, 0.0)
    }
}

/// Smooth ease-out curve for visual progress clamping.
pub fn smooth_clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}
