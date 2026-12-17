use std::sync::Mutex;
use std::time::Instant;

/// A single bounded token bucket.
pub(crate) struct TokenBucket {
    tokens: f64,
    max_tokens: f64,
    refill_rate: f64, // tokens per second
    last_refill: Instant,
}

impl TokenBucket {
    pub(crate) fn new(max_tokens: f64, refill_rate: f64) -> Self {
        Self {
            tokens: max_tokens,
            max_tokens,
            refill_rate,
            last_refill: Instant::now(),
        }
    }

    pub(crate) fn try_consume(&mut self, tokens: f64) -> bool {
        self.refill();
        if self.tokens >= tokens {
            self.tokens -= tokens;
            true
        } else {
            false
        }
    }

    fn refill(&mut self) {
        let now = Instant::now();
        let elapsed = now.duration_since(self.last_refill).as_secs_f64();
        self.tokens = (self.tokens + elapsed * self.refill_rate).min(self.max_tokens);
        self.last_refill = now;
    }
}

/// Two node-scoped spend buckets (RFC-0981 Rule D9a).
///
/// The limiter used to hold two never-evicted maps — one keyed on a
/// sender-chosen payload field and one on a self-asserted transport sender id.
/// Neither key is an authenticated sender identity at this layer, and both
/// maps grew without bound.
///
/// D9a replaces both with **exactly two node-scoped buckets**: an inbound spend
/// bucket (both inbound `handle_forward_request` call sites) and a separate
/// outbound `route()` limiter. A single shared bucket would let an inbound
/// flood deny the node's own `route()`; the two buckets are separate so it
/// cannot. Each bucket is fixed-size state owned by the receiver, so no map
/// and no eviction policy is needed.
pub struct RateLimiter {
    inbound: Mutex<TokenBucket>,
    outbound: Mutex<TokenBucket>,
}

impl RateLimiter {
    pub fn new(max_sustained: u32, max_burst: u32) -> Self {
        let make = || TokenBucket::new(max_burst as f64, max_sustained as f64);
        Self {
            inbound: Mutex::new(make()),
            outbound: Mutex::new(make()),
        }
    }

    /// Charge one unit to the node-scoped **inbound** spend bucket.
    pub fn check_inbound(&self) -> bool {
        self.inbound.lock().unwrap().try_consume(1.0)
    }

    /// Charge one unit to the node-scoped **outbound** `route()` bucket.
    pub fn check_outbound(&self) -> bool {
        self.outbound.lock().unwrap().try_consume(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rate_limiter_allows_within_limit() {
        let rl = RateLimiter::new(100, 200);
        for _ in 0..100 {
            assert!(rl.check_inbound());
        }
    }

    #[test]
    fn rate_limiter_blocks_over_burst() {
        let rl = RateLimiter::new(10, 10);
        for _ in 0..10 {
            assert!(rl.check_inbound());
        }
        assert!(!rl.check_inbound());
    }

    /// D9a / TV-0981-24 — an exhausted inbound bucket does not rate-limit the
    /// separate outbound bucket.
    #[test]
    fn rate_limiter_inbound_and_outbound_buckets_are_separate() {
        let rl = RateLimiter::new(0, 3);
        for _ in 0..3 {
            assert!(rl.check_inbound());
        }
        assert!(!rl.check_inbound(), "inbound bucket must be exhausted");
        assert!(
            rl.check_outbound(),
            "an inbound flood must not consume the outbound route() bucket"
        );
    }

    /// D9a — the bucket is node-scoped, not keyed on a caller-supplied id.
    /// The same bucket is charged regardless of who is calling.
    #[test]
    fn rate_limiter_is_node_scoped() {
        let rl = RateLimiter::new(0, 2);
        assert!(rl.check_inbound());
        assert!(rl.check_inbound());
        assert!(
            !rl.check_inbound(),
            "all callers share the one node-scoped bucket"
        );
    }

    #[test]
    fn rate_limiter_token_refill() {
        let rl = RateLimiter::new(100, 2);
        assert!(rl.check_outbound());
        assert!(rl.check_outbound());
        assert!(!rl.check_outbound());
        // Wait for refill (refill_rate = 100/s, so ~10ms per token)
        std::thread::sleep(std::time::Duration::from_millis(20));
        assert!(rl.check_outbound());
    }

    #[test]
    fn rate_limiter_default_config() {
        let rl = RateLimiter::new(0, 500);
        for _ in 0..500 {
            assert!(rl.check_inbound());
        }
        assert!(!rl.check_inbound());
    }

    /// D9a / TV-0981-29 — the two never-evicted maps are gone, and the limiter
    /// holds exactly the two node-scoped buckets.
    ///
    /// The needles are assembled at runtime so this test's own source cannot
    /// satisfy the match it forbids.
    #[test]
    fn tv_0981_29_node_scoped_buckets_replace_the_never_evicted_maps() {
        let source = include_str!("ratelimit.rs");
        let consumer = ["consumer", "_buckets"].concat();
        let peer = ["peer", "_buckets"].concat();
        let map = ["BTree", "Map"].concat();
        assert!(
            !source.contains(&consumer),
            "the per-consumer map must be removed (D9a)"
        );
        assert!(
            !source.contains(&peer),
            "the per-peer map must be removed (D9a)"
        );
        assert!(
            !source.contains(&map),
            "the node-scoped buckets must not be stored in a map (D9a)"
        );
        // Two fixed fields, no growth per caller.
        assert!(source.contains("inbound: Mutex<TokenBucket>"));
        assert!(source.contains("outbound: Mutex<TokenBucket>"));
    }
}
