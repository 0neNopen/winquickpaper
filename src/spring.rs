#[derive(Default, Debug)]
pub struct Spring {
    pub pos: f32,
    pub target: f32,
    velocity: f32,
}
impl Spring {
    pub fn jump(&mut self, to: f32) {
        self.pos = to;
        self.target = to;
        self.velocity = 0.;
    }
    pub fn moving(&self) -> bool {
        self.pos != self.target || self.velocity != 0.
    }
    pub fn step(&mut self, seconds: f32) {
        let mut remaining = seconds.clamp(0., 0.05);
        while remaining > 0. {
            let dt = remaining.min(1. / 120.);
            self.velocity += ((self.target - self.pos) * 280. - self.velocity * 30.) * dt;
            self.pos += self.velocity * dt;
            remaining -= dt;
        }
        let precision = (self.pos.abs() * f32::EPSILON * 8.).max(0.001);
        if (self.target - self.pos).abs() < precision && self.velocity.abs() < precision * 5. {
            self.jump(self.target);
        }
    }
}
pub fn ease_out_cubic(t: f32) -> f32 {
    1. - (1. - t.clamp(0., 1.)).powi(3)
}
pub type Quad = [(f32, f32); 4];
pub fn parallelogram(cx: f32, cy: f32, w: f32, h: f32, angle: f32) -> Quad {
    let d = h * angle.to_radians().tan() / 2.;
    let (l, r, t, b) = (cx - w / 2., cx + w / 2., cy - h / 2., cy + h / 2.);
    [(l + d, t), (r + d, t), (r - d, b), (l - d, b)]
}
pub fn hit(q: &Quad, x: f32, y: f32) -> bool {
    (0..4).all(|i| {
        let (ax, ay) = q[i];
        let (bx, by) = q[(i + 1) % 4];
        (bx - ax) * (y - ay) - (by - ay) * (x - ax) >= 0.
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settles() {
        let mut s = Spring {
            target: -5.,
            ..Default::default()
        };
        s.step(1.);
        assert!(s.moving() && s.pos > -5.);
        for _ in 0..240 {
            s.step(1. / 144.);
        }
        assert!(!s.moving());
        assert_eq!(s.pos, -5.);
        assert_eq!(ease_out_cubic(0.5), 0.875);
    }
    #[test]
    fn parallelogram_hit_test() {
        let q = parallelogram(50., 50., 60., 100., 15.);
        assert!(hit(&q, 50., 50.) && hit(&q, 90., 1.));
        assert!(!hit(&q, 20., 1.) && !hit(&q, 90., 99.));
    }
}
