use super::*;
use rand::{SeedableRng, seq::IndexedRandom};
use rand_chacha::ChaCha8Rng;

pub struct RandomBot(ChaCha8Rng);

impl RandomBot {
    pub fn new(seed: u64) -> Self {
        RandomBot(ChaCha8Rng::seed_from_u64(seed))
    }
}

impl Bot for RandomBot {
    fn act(&mut self, view: &PlayerView) -> Decision {
        Decision::new(*view.legal_actions().choose(&mut self.0).unwrap(), "Picked at random")
    }
}
