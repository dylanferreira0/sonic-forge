//! Fixed-size loudness histogram (0.01 LU bins from -70 to +10 LUFS) used for gating.
//! Each bin keeps a count and the summed mean-square energy, so means stay exact and only the
//! gate threshold is quantised to 0.01 LU.

pub const MIN_LUFS: f64 = -70.0;
const MAX_LUFS: f64 = 10.0;
const BIN: f64 = 0.01;
const BINS: usize = ((MAX_LUFS - MIN_LUFS) / BIN) as usize;

pub fn lufs_from_energy(z: f64) -> f64 {
    if z <= 1e-14 {
        crate::FLOOR_DB
    } else {
        (-0.691 + 10.0 * z.log10()).max(crate::FLOOR_DB)
    }
}

#[derive(Debug, Clone)]
pub struct Histogram {
    count: Vec<u32>,
    energy: Vec<f64>,
}

impl Histogram {
    pub fn new() -> Self {
        Self { count: vec![0; BINS], energy: vec![0.0; BINS] }
    }

    pub fn clear(&mut self) {
        self.count.fill(0);
        self.energy.fill(0.0);
    }

    /// Add one block. Blocks at or below the absolute gate (-70 LUFS) are dropped.
    pub fn add(&mut self, lufs: f64, z: f64) {
        if lufs <= MIN_LUFS {
            return;
        }
        let i = (((lufs - MIN_LUFS) / BIN) as usize).min(BINS - 1);
        self.count[i] += 1;
        self.energy[i] += z;
    }

    /// First bin whose loudness is at or above `lufs`.
    fn start_bin(lufs: f64) -> usize {
        if lufs <= MIN_LUFS {
            0
        } else {
            (((lufs - MIN_LUFS) / BIN).ceil() as usize).min(BINS)
        }
    }

    fn totals(&self, from: usize) -> (u64, f64) {
        let mut n = 0u64;
        let mut e = 0.0;
        for i in from..BINS {
            n += self.count[i] as u64;
            e += self.energy[i];
        }
        (n, e)
    }

    /// Mean loudness of blocks above the absolute gate and above `relative_gate_lu` below their
    /// own mean. `None` when no block passes.
    pub fn gated_mean(&self, relative_gate_lu: f64) -> Option<f64> {
        let (n, e) = self.totals(0);
        if n == 0 {
            return None;
        }
        let threshold = lufs_from_energy(e / n as f64) + relative_gate_lu;
        let (n2, e2) = self.totals(Self::start_bin(threshold));
        if n2 == 0 {
            return None;
        }
        Some(lufs_from_energy(e2 / n2 as f64))
    }

    /// Loudness range (EBU Tech 3342): spread between the 10th and 95th percentile of blocks
    /// passing the absolute gate and a relative gate 20 LU below their mean.
    pub fn range(&self) -> f64 {
        let (n, e) = self.totals(0);
        if n == 0 {
            return 0.0;
        }
        let threshold = lufs_from_energy(e / n as f64) - 20.0;
        let start = Self::start_bin(threshold);
        let (n2, _) = self.totals(start);
        if n2 == 0 {
            return 0.0;
        }
        let rank = |fraction: f64| -> f64 {
            let target = (fraction * (n2 - 1) as f64).round() as u64;
            let mut seen = 0u64;
            for (i, &count) in self.count.iter().enumerate().take(BINS).skip(start) {
                seen += count as u64;
                if seen > target {
                    return MIN_LUFS + (i as f64 + 0.5) * BIN;
                }
            }
            MAX_LUFS
        };
        (rank(0.95) - rank(0.10)).max(0.0)
    }
}

impl Default for Histogram {
    fn default() -> Self {
        Self::new()
    }
}
