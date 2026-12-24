use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Glass,
    Goggles,
    Wrench,
    Hat,
    Jaw,
    Bubble,
}

#[derive(Clone, Copy, Default)]
pub(crate) struct Pose {
    pub(crate) turn: f32,
    pub(crate) scale: f32,
    pub(crate) before: (f32, f32),
    pub(crate) after: (f32, f32),
    pub(crate) alpha: f32,
}

const REST: Pose = Pose {
    turn: 0.,
    scale: 1.,
    before: (0., 0.),
    after: (0., 0.),
    alpha: 1.,
};

impl Part {
    pub(crate) fn pivot(self) -> (f32, f32) {
        match self {
            Part::Glass => (96., 98.),
            Part::Goggles => (86., 48.),
            Part::Wrench => (74., 104.),
            Part::Hat => (86., 36.),
            Part::Jaw => (110., 57.),
            Part::Bubble => (112., 38.),
        }
    }

    pub(crate) fn holds(self) -> bool {
        matches!(self, Part::Goggles | Part::Bubble)
    }

    pub(crate) fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Part::Goggles => 450,
            Part::Bubble => 350,
            Part::Glass => 900,
            Part::Wrench | Part::Hat => 800,
            Part::Jaw => 1000,
        })
    }

    pub(crate) fn rest(self) -> Pose {
        match self {
            Part::Bubble => Pose {
                scale: 0.3,
                before: (-20., 30.),
                alpha: 0.,
                ..REST
            },
            _ => REST,
        }
    }

    pub(crate) fn held(self) -> Pose {
        match self {
            Part::Goggles => Pose {
                turn: 5.,
                after: (1., 17.),
                ..REST
            },
            Part::Wrench => Pose { turn: -14., ..REST },
            _ => REST,
        }
    }

    pub(crate) fn still(self, hovered: bool) -> Pose {
        if hovered { self.held() } else { self.rest() }
    }

    pub(crate) fn toward(self, hovered: bool, t: f32) -> Pose {
        let (from, to) = if hovered {
            (self.rest(), self.held())
        } else {
            (self.held(), self.rest())
        };
        let moved = spring(t);
        let mut pose = mix(from, to, moved);
        if self == Part::Bubble {
            pose.scale = mix_f(from.scale, to.scale, moved).max(0.);
            pose.alpha = mix_f(from.alpha, to.alpha, (t / 0.57).min(1.));
        }
        pose
    }

    pub(crate) fn once(self, t: f32) -> Pose {
        let turn = |keys: &[(f32, f32)]| Pose {
            turn: keyed(keys, t),
            ..REST
        };
        match self {
            Part::Glass => turn(&[(0., 0.), (0.4, -8.), (1., 0.)]),
            Part::Wrench => turn(&[(0., 0.), (0.25, -26.), (0.5, 6.), (0.75, -14.), (1., 0.)]),
            Part::Jaw => turn(&[(0., 0.), (0.25, 16.), (0.5, 0.), (0.75, 16.), (1., 0.)]),
            Part::Hat => {
                let keys = [(0., 0.), (0.25, 1.), (0.5, 0.), (1., 0.)];
                let k = keyed(&keys, t);
                Pose {
                    turn: -6. * k,
                    after: (0., -4. * k),
                    ..REST
                }
            }
            Part::Goggles | Part::Bubble => self.rest(),
        }
    }

    pub(crate) fn opacity(self, pose: Pose) -> f32 {
        if self == Part::Bubble { pose.alpha } else { 1. }
    }

    pub(crate) fn words(self, t: f32, hovered: bool) -> f32 {
        let shown = if hovered { t } else { 1. - t };
        ((shown - 0.45) / 0.55).clamp(0., 1.)
    }
}

fn mix_f(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix(a: Pose, b: Pose, t: f32) -> Pose {
    Pose {
        turn: mix_f(a.turn, b.turn, t),
        scale: mix_f(a.scale, b.scale, t),
        before: (
            mix_f(a.before.0, b.before.0, t),
            mix_f(a.before.1, b.before.1, t),
        ),
        after: (
            mix_f(a.after.0, b.after.0, t),
            mix_f(a.after.1, b.after.1, t),
        ),
        alpha: mix_f(a.alpha, b.alpha, t),
    }
}

fn keyed(keys: &[(f32, f32)], t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    let at = keys
        .windows(2)
        .find(|pair| t <= pair[1].0)
        .unwrap_or(&keys[keys.len() - 2..]);
    let ((t0, v0), (t1, v1)) = (at[0], at[1]);
    let local = if t1 > t0 { (t - t0) / (t1 - t0) } else { 1. };
    mix_f(v0, v1, gpui_kit::ease_in_out(local))
}

fn spring(t: f32) -> f32 {
    bezier((0.3, 1.7), (0.5, 1.), t)
}

fn bezier(p1: (f32, f32), p2: (f32, f32), t: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| {
        let r = 1. - s;
        3. * r * r * s * a + 3. * r * s * s * b + s * s * s
    };
    let (mut lo, mut hi) = (0., 1.);
    let mut s = t;
    for _ in 0..24 {
        let x = curve(p1.0, p2.0, s);
        if (x - t).abs() < 1e-4 {
            break;
        }
        if x < t {
            lo = s;
        } else {
            hi = s;
        }
        s = (lo + hi) / 2.;
    }
    curve(p1.1, p2.1, s)
}
