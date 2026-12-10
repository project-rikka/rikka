use glam::Vec3;

const GUST_RATE: f64 = 0.35;
const GUST_SEED: u64 = 0x9e37_79b9_7f4a_7c15;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wind {
    pub direction: Vec3,
    pub speed: f32,
    pub turbulence: f32,
    pub gust: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Airflow {
    pub velocity: Vec3,
    pub turbulence: f32,
}

impl Airflow {
    pub const STILL: Airflow = Airflow {
        velocity: Vec3::ZERO,
        turbulence: 0.0,
    };
}

impl Wind {
    pub const CALM: Wind = Wind {
        direction: Vec3::NEG_Z,
        speed: 0.0,
        turbulence: 0.0,
        gust: 0.0,
    };

    #[must_use]
    pub fn velocity(&self) -> Vec3 {
        self.direction.normalize_or_zero() * self.speed
    }

    #[must_use]
    pub fn airflow_at(&self, time: f64) -> Airflow {
        let gust = 1.0 + self.gust * noise(time * GUST_RATE);
        let velocity = self.velocity() * gust.max(0.0);
        match velocity.is_finite() && self.turbulence.is_finite() {
            true => Airflow {
                velocity,
                turbulence: self.turbulence.max(0.0),
            },
            false => Airflow::STILL,
        }
    }
}

impl Default for Wind {
    fn default() -> Wind {
        Wind::CALM
    }
}

fn noise(at: f64) -> f32 {
    if !at.is_finite() {
        return 0.0;
    }
    let cell = at.floor();
    let t = (at - cell) as f32;
    let eased = t * t * (3.0 - 2.0 * t);
    let left = lattice(cell as i64);
    let right = lattice(cell as i64 + 1);
    left + (right - left) * eased
}

fn lattice(cell: i64) -> f32 {
    let mut h = (cell as u64).wrapping_mul(GUST_SEED);
    h ^= h >> 31;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 29;
    (h >> 40) as f32 / (1u64 << 23) as f32 - 1.0
}
