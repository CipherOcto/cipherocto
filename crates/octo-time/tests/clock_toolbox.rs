//! Clock toolbox gates.
//!
//! Each test makes one refusal reachable. The registry is where the gates
//! live — a source's capabilities are a claim, and these assert the claim is
//! checked against both the reading and what the caller says it can provide.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use octo_scope::{ScopeId, ScopeKind};
use octo_time::clock::{
    BoundedLocalClock, ClockCapabilities, ClockError, ClockId, ClockRegistry, CounterClock,
    EpochReading, EpochSource, PinnedEpochSource, Provided, RealTimeRelation, Requirements,
    TimeBounds,
};

fn scope() -> ScopeId {
    ScopeId::new(ScopeKind::DOMAIN, [0x11; 32])
}

/// A source whose reading and declaration are set independently, so a test can
/// make them contradict.
struct Liar {
    clock: ClockId,
    capabilities: ClockCapabilities,
    reading: EpochReading,
}

impl EpochSource for Liar {
    fn id(&self) -> ClockId {
        self.clock
    }

    fn capabilities(&self) -> ClockCapabilities {
        self.capabilities
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        Ok(self.reading)
    }
}

/// A source that needs a consensus, which the tree does not have.
struct ConsensusClock;

impl EpochSource for ConsensusClock {
    fn id(&self) -> ClockId {
        ClockId(0x0300)
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::Bounded { precision_ms: 100 },
            monotonic: true,
            byzantine_tolerance_bps: Some(6_666),
            requires: Requirements {
                consensus: true,
                ..Requirements::NONE
            },
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        Ok(EpochReading {
            epoch: 7,
            real_time: Some(TimeBounds {
                earliest_ms: 1_000,
                latest_ms: 1_100,
            }),
        })
    }
}

/// A source that always refuses.
struct RefusingClock;

impl EpochSource for RefusingClock {
    fn id(&self) -> ClockId {
        ClockId(0x0301)
    }

    fn capabilities(&self) -> ClockCapabilities {
        ClockCapabilities {
            real_time: RealTimeRelation::None,
            monotonic: true,
            byzantine_tolerance_bps: None,
            requires: Requirements::NONE,
        }
    }

    fn read(&self, _scope: &ScopeId) -> Result<EpochReading, ClockError> {
        Err(ClockError::SourceRefused {
            clock: self.id(),
            reason: "no source is wired".to_string(),
        })
    }
}

#[test]
fn the_builtins_register_the_two_self_contained_clocks() {
    let registry = ClockRegistry::with_builtins();
    assert_eq!(registry.ids(), vec![ClockId::FIXED, ClockId::COUNTER]);
    assert!(
        !registry.contains(ClockId::BOUNDED_LOCAL),
        "the bounded clock needs a time function, so it is not a built-in"
    );
}

#[test]
fn a_counter_clock_is_monotone_and_has_no_real_time() {
    let registry = ClockRegistry::with_builtins();
    let first = registry
        .now(ClockId::COUNTER, &scope(), &Provided::NOTHING)
        .expect("reads");
    let second = registry
        .now(ClockId::COUNTER, &scope(), &Provided::NOTHING)
        .expect("reads");
    assert!(second.epoch > first.epoch, "a counter never repeats");
    assert_eq!(first.real_time, None, "a counter has no real-time relation");
}

#[test]
fn an_unregistered_clock_is_refused() {
    let registry = ClockRegistry::with_builtins();
    let err = registry
        .now(ClockId::BOUNDED_LOCAL, &scope(), &Provided::NOTHING)
        .expect_err("not registered");
    assert_eq!(
        err,
        ClockError::UnregisteredClock {
            clock: ClockId::BOUNDED_LOCAL
        }
    );
}

#[test]
fn a_duplicate_clock_is_refused_even_when_byte_identical() {
    let registry = ClockRegistry::new();
    registry
        .register(Arc::new(PinnedEpochSource::new(1)))
        .expect("first registers");
    let err = registry
        .register(Arc::new(PinnedEpochSource::new(1)))
        .expect_err("duplicate");
    assert_eq!(
        err,
        ClockError::DuplicateClock {
            clock: ClockId::FIXED
        }
    );
}

#[test]
fn a_reserved_clock_id_is_refused() {
    let registry = ClockRegistry::new();
    let reserved = ClockId(0x0010);
    assert!(reserved.is_reserved());
    let err = registry
        .register(Arc::new(Liar {
            clock: reserved,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::None,
                monotonic: true,
                byzantine_tolerance_bps: None,
                requires: Requirements::NONE,
            },
            reading: EpochReading {
                epoch: 1,
                real_time: None,
            },
        }))
        .expect_err("reserved");
    assert_eq!(err, ClockError::ReservedId { clock: reserved });
}

/// A source claiming a bounded real-time relation while requiring nothing that
/// could produce one is unsound, and the registry refuses it at registration.
#[test]
fn an_unsound_declaration_is_refused_at_registration() {
    let registry = ClockRegistry::new();
    let clock = ClockId(0x0400);
    let err = registry
        .register(Arc::new(Liar {
            clock,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::Bounded { precision_ms: 10 },
                monotonic: true,
                byzantine_tolerance_bps: None,
                // Requires nothing, yet claims a real-time bound.
                requires: Requirements::NONE,
            },
            reading: EpochReading {
                epoch: 1,
                real_time: Some(TimeBounds {
                    earliest_ms: 0,
                    latest_ms: 10,
                }),
            },
        }))
        .expect_err("unsound");
    assert_eq!(err, ClockError::UnsoundDeclaration { clock });
}

/// The gate that makes "PBTS needs a consensus" enforceable: a source that
/// needs one refuses on a node that says it has none.
#[test]
fn a_source_needing_consensus_refuses_without_one() {
    let registry = ClockRegistry::new();
    registry
        .register(Arc::new(ConsensusClock))
        .expect("a consensus-requiring clock may be registered");

    let err = registry
        .now(ClockId(0x0300), &scope(), &Provided::NOTHING)
        .expect_err("no consensus");
    assert!(
        matches!(err, ClockError::UnsatisfiedRequirement { required, .. } if required.consensus),
        "got {err:?}"
    );

    // With one, it reads.
    let provided = Provided {
        consensus: true,
        ..Provided::NOTHING
    };
    let reading = registry
        .now(ClockId(0x0300), &scope(), &provided)
        .expect("reads with a consensus");
    assert_eq!(reading.epoch, 7);
}

#[test]
fn a_source_refusal_surfaces_with_its_reason() {
    let registry = ClockRegistry::new();
    registry
        .register(Arc::new(RefusingClock))
        .expect("registers");
    let err = registry
        .now(ClockId(0x0301), &scope(), &Provided::NOTHING)
        .expect_err("refuses");
    assert!(
        matches!(&err, ClockError::SourceRefused { reason, .. } if reason == "no source is wired"),
        "got {err:?}"
    );
}

#[test]
fn a_bounded_clock_needs_a_local_clock() {
    let registry = ClockRegistry::new();
    let now = Arc::new(AtomicU64::new(10_000));
    let handle = Arc::clone(&now);
    registry
        .register(Arc::new(BoundedLocalClock::new(
            Arc::new(move || handle.load(Ordering::SeqCst)),
            50,
            1_000,
        )))
        .expect("registers");

    let err = registry
        .now(ClockId::BOUNDED_LOCAL, &scope(), &Provided::NOTHING)
        .expect_err("no local clock");
    assert!(matches!(err, ClockError::UnsatisfiedRequirement { .. }));

    let reading = registry
        .now(ClockId::BOUNDED_LOCAL, &scope(), &Provided::LOCAL_CLOCK)
        .expect("reads");
    assert_eq!(reading.epoch, 10, "10_000 ms over a 1_000 ms epoch");
    assert_eq!(
        reading.real_time,
        Some(TimeBounds {
            earliest_ms: 9_950,
            latest_ms: 10_050,
        }),
        "the reading is an interval, not an integer"
    );
}

/// A source declaring no real-time relation must not return bounds.
#[test]
fn bounds_from_a_source_declaring_none_are_refused() {
    let registry = ClockRegistry::new();
    let clock = ClockId(0x0401);
    registry
        .register(Arc::new(Liar {
            clock,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::None,
                monotonic: true,
                byzantine_tolerance_bps: None,
                requires: Requirements::NONE,
            },
            reading: EpochReading {
                epoch: 1,
                real_time: Some(TimeBounds {
                    earliest_ms: 0,
                    latest_ms: 10,
                }),
            },
        }))
        .expect("registers");
    let err = registry
        .now(clock, &scope(), &Provided::NOTHING)
        .expect_err("contradicts its declaration");
    assert!(
        matches!(err, ClockError::InconsistentReading { .. }),
        "got {err:?}"
    );
}

/// A source declaring a bounded relation must return bounds.
#[test]
fn a_bounded_source_returning_no_bounds_is_refused() {
    let registry = ClockRegistry::new();
    let clock = ClockId(0x0402);
    registry
        .register(Arc::new(Liar {
            clock,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::Bounded { precision_ms: 10 },
                monotonic: true,
                byzantine_tolerance_bps: None,
                requires: Requirements {
                    local_clock: true,
                    ..Requirements::NONE
                },
            },
            reading: EpochReading {
                epoch: 1,
                real_time: None,
            },
        }))
        .expect("registers");
    let err = registry
        .now(clock, &scope(), &Provided::LOCAL_CLOCK)
        .expect_err("contradicts its declaration");
    assert!(
        matches!(err, ClockError::InconsistentReading { .. }),
        "got {err:?}"
    );
}

#[test]
fn an_inverted_window_is_refused() {
    let registry = ClockRegistry::new();
    let clock = ClockId(0x0403);
    registry
        .register(Arc::new(Liar {
            clock,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::Bounded { precision_ms: 100 },
                monotonic: true,
                byzantine_tolerance_bps: None,
                requires: Requirements {
                    local_clock: true,
                    ..Requirements::NONE
                },
            },
            reading: EpochReading {
                epoch: 1,
                real_time: Some(TimeBounds {
                    earliest_ms: 500,
                    latest_ms: 100,
                }),
            },
        }))
        .expect("registers");
    let err = registry
        .now(clock, &scope(), &Provided::LOCAL_CLOCK)
        .expect_err("inverted");
    assert!(
        matches!(err, ClockError::InconsistentReading { .. }),
        "got {err:?}"
    );
}

/// A window wider than `2 * precision` contradicts the declared precision.
#[test]
fn a_window_wider_than_the_declared_precision_is_refused() {
    let registry = ClockRegistry::new();
    let clock = ClockId(0x0404);
    registry
        .register(Arc::new(Liar {
            clock,
            capabilities: ClockCapabilities {
                real_time: RealTimeRelation::Bounded { precision_ms: 10 },
                monotonic: true,
                byzantine_tolerance_bps: None,
                requires: Requirements {
                    local_clock: true,
                    ..Requirements::NONE
                },
            },
            reading: EpochReading {
                epoch: 1,
                real_time: Some(TimeBounds {
                    earliest_ms: 0,
                    latest_ms: 1_000, // width 1000, precision allows 20
                }),
            },
        }))
        .expect("registers");
    let err = registry
        .now(clock, &scope(), &Provided::LOCAL_CLOCK)
        .expect_err("too wide");
    assert!(
        matches!(err, ClockError::InconsistentReading { .. }),
        "got {err:?}"
    );
}

/// The consumer-side fence: a regressed epoch is refused.
#[test]
fn a_regressed_epoch_is_refused_by_the_fence() {
    let registry = ClockRegistry::new();
    let fixed = Arc::new(PinnedEpochSource::new(10));
    registry
        .register(Arc::clone(&fixed) as Arc<dyn EpochSource>)
        .expect("registers");

    registry
        .now(ClockId::FIXED, &scope(), &Provided::NOTHING)
        .expect("reads 10");

    fixed.set(9);
    let err = registry
        .now(ClockId::FIXED, &scope(), &Provided::NOTHING)
        .expect_err("regressed");
    assert_eq!(
        err,
        ClockError::EpochRegressed {
            clock: ClockId::FIXED,
            read: 9,
            last: 10,
        }
    );

    // Discarding the fence is deliberate, and then the lower epoch is accepted.
    registry.reset_fence(ClockId::FIXED, &scope());
    let reading = registry
        .now(ClockId::FIXED, &scope(), &Provided::NOTHING)
        .expect("reads after reset");
    assert_eq!(reading.epoch, 9);
}

/// The fence is per scope: one scope regressing does not fence another.
#[test]
fn the_fence_is_per_scope() {
    let registry = ClockRegistry::new();
    let fixed = Arc::new(PinnedEpochSource::new(10));
    registry
        .register(Arc::clone(&fixed) as Arc<dyn EpochSource>)
        .expect("registers");

    let other = ScopeId::new(ScopeKind::DOMAIN, [0x22; 32]);
    registry
        .now(ClockId::FIXED, &scope(), &Provided::NOTHING)
        .expect("reads");
    fixed.set(5);
    registry
        .now(ClockId::FIXED, &other, &Provided::NOTHING)
        .expect("a different scope has its own fence");
}

/// The built-in `CounterClock` is the monotone option, and says so.
#[test]
fn the_counter_declares_monotonicity_and_no_byzantine_claim() {
    let counter = CounterClock::new(1);
    let caps = counter.capabilities();
    assert!(caps.monotonic);
    assert_eq!(caps.real_time, RealTimeRelation::None);
    assert_eq!(
        caps.byzantine_tolerance_bps, None,
        "no built-in makes a Byzantine fault-tolerance claim"
    );
}
