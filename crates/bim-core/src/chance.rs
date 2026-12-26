//! For the tests: numbers that look drawn at random and are the same on every run, so that a case
//! that fails fails again (xorshift, 64 bits).

pub(crate) struct Chance(u64);

impl Chance {
    /// The `seed`th row of numbers.
    pub fn new(seed: u64) -> Self {
        let mut chance = Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
        // the first few of seeds next to each other are alike
        (0..4).for_each(|_| {
            chance.next();
        });
        chance
    }

    /// From 0 up to 1.
    pub fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn between(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.next()
    }

    /// 0 up to `n`.
    pub fn below(&mut self, n: usize) -> usize {
        ((self.next() * n as f64) as usize).min(n - 1)
    }

    pub fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }

    /// Whether it falls so, as often as `share` of the times.
    pub fn falls(&mut self, share: f64) -> bool {
        self.next() < share
    }
}
