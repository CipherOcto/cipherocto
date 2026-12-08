//! The ORR-side wires from the clock registry to the two source-side decisions
//! RFC-0858 binds to the network's epoch: route rotation (§9) and route
//! construction (§2.1). Also RFC-0850 §R-Epoch and RFC-0855p-b §R-Clock.
//!
//! # What this is, and what moved out
//!
//! The **epoch sources are not here.** They live in `octo_time::epoch`, the
//! canonical home for clock, epoch and finality substrate, because a source over
//! an agreed time or an agreed height is not ORR-specific and other layers need
//! the same vocabulary. What stays here is what is genuinely ORR's: the
//! one-hour floor RFC-0858 mandates, the two wires that read the network's
//! epoch and refuse to act without it, and the source-secret binding.
//!
//! RFC-0858 requires a source to build routes against **the network's epoch** —
//! "a monotonically increasing u64 that the network advances on a fixed
//! schedule" — and forbids a locally invented one. RFC-0850 §5.3 forbids
//! consensus ordering depending on NTP, platform timestamps or the local system
//! clock. So [`BoundedLocalClock`](octo_time::clock::BoundedLocalClock) is
//! **not** a conforming source for this RFC: it declares `requires.local_clock`,
//! which is exactly the dependence §5.3 prohibits.
//!
//! # Epoch zero is reserved, so the series starts at 1
//!
//! Two Layer B types make epoch 0 **unrepresentable**, and one of them encodes a
//! substrate rule in it: `SeatBinding` refuses a zero epoch because "the
//! advertisement rule is that an advertisement is admissible only when the
//! writer is real, which the substrate expresses as `epoch != 0`", and
//! `nullifier_checked` refuses it for the same reason — an uninitialised epoch
//! would otherwise produce a value indistinguishable from a real one.
//!
//! So a source that reported epoch 0 at genesis would hand its consumer a value
//! the consumer is built to read as *unset*: an unreal writer could be
//! advertised, which is precisely what making zero unrepresentable exists to
//! prevent. Every source in `octo_time::epoch` therefore numbers the first
//! epoch 1, and the single statement of that rule is
//! [`is_reserved_epoch`](octo_time::epoch::is_reserved_epoch).
//!
//! # It refuses in this tree, and that is the point
//!
//! Nothing in this tree produces an agreed time or an agreed finalized height.
//! RFC-0850 §R-Epoch says so plainly: `block_height` and `chain_block_height`
//! are consumed as parameters and observed as values, never emitted. So the
//! sources declare `requires.consensus`, and the registry refuses them on any
//! node that has not declared one. **A source that returns a plausible number
//! when it cannot stand behind it is the defect RFC-0855p-b §R-Clock-2 exists
//! to prevent.**
//!
//! This module therefore does not make the epoch available. It makes the
//! **absence** of the epoch a runtime refusal instead of an unsatisfiable
//! requirement buried in prose.
//!
//! # Layer discipline
//!
//! Layer C. The observation and the registry come from the caller; this module
//! performs no I/O and reads no clock.

use octo_scope::ScopeId;
use octo_time::clock::{ClockError, ClockId, ClockRegistry, Provided};

/// The minimum epoch length RFC-0858 §Operational Requirements permits, in
/// milliseconds: "at least **1 hour**".
///
/// This is **policy**, so it stays here with the RFC that mandates it. The
/// epoch sources live in `octo_time::epoch` and take the minimum as a
/// constructor parameter precisely so this crate's floor is not baked into the
/// substrate.
pub const MIN_EPOCH_LENGTH_MS: u64 = 3_600_000;

/// Why a rotation decision could not be made.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum RotationReadError {
    /// The clock registry refused to produce an epoch.
    ///
    /// RFC-0858's source-side rule: "A source that cannot learn the network's
    /// epoch MUST NOT construct a route", and it MUST NOT default to epoch zero
    /// either — `0` is reserved as the "unset" encoding by `SeatBinding` and
    /// `nullifier_checked`, so both sources number the first epoch 1 and a
    /// default of `0` would read as "no real writer" rather than as a genesis
    /// epoch.
    #[error("cannot learn the network's epoch, so no rotation decision may be made")]
    NoEpoch(#[from] ClockError),
}

/// Whether the rotator should rotate, reading the epoch from `registry`.
///
/// This is the wire from the clock toolbox to route rotation. It is
/// deliberately fallible: [`RouteRotator::should_rotate`] keeps its pure
/// epoch-parameter form for callers that already hold an epoch, and this
/// function is the one that goes and gets one.
///
/// A refusal is **not** converted to `false`. Returning `false` would mean "no
/// rotation needed", which is a decision — and RFC-0858 forbids making one
/// without the network's epoch.
pub fn should_rotate_at(
    rotator: &crate::orr::route::RouteRotator,
    registry: &ClockRegistry,
    clock: ClockId,
    scope: &ScopeId,
    provided: &Provided,
) -> Result<bool, RotationReadError> {
    let reading = registry.now(clock, scope, provided)?;
    Ok(rotator.should_rotate(reading.epoch))
}

/// Why a route could not be constructed against the network's epoch.
///
/// This wraps rather than extends [`OrrError`](crate::orr::error::OrrError):
/// that enum is the RFC's frozen error surface, with a variant count and a
/// monitoring reason-name table that an additive variant would silently
/// invalidate. The epoch gates are this module's own obligation, so they get
/// their own type.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ConstructionReadError {
    /// The clock registry refused to produce an epoch.
    ///
    /// RFC-0858 §2.1: "A source that cannot learn the network's epoch MUST NOT
    /// construct a route, and MUST NOT default to epoch zero."
    #[error("cannot learn the network's epoch, so no route may be constructed")]
    NoEpoch(#[from] ClockError),
    /// The plan carries an epoch that is not the network's current one.
    ///
    /// This is the locally-invented epoch §2.1 prohibits. It is refused rather
    /// than corrected, and it is refused at **every** difference, in both
    /// directions: a past epoch builds a route that is expired on arrival, and a
    /// future one is an epoch no relay will ever agree with. Neither is
    /// detectable downstream — `route_epoch` is inside the route id preimage and
    /// the route id is a one-way digest, so no relay can recover the epoch and
    /// check it (§2.1). The source is the only place this can be caught, and it
    /// is caught before any key material is derived from the wrong value.
    #[error("the plan's epoch {planned} is not the network's epoch {network}")]
    EpochMismatch { planned: u64, network: u64 },
    /// The plan's source onion secret has already served a different epoch.
    ///
    /// RFC-0858 §3.3's rotation MUST, refused at the boundary rather than left
    /// to the caller's discipline.
    #[error("source onion secret has already served another epoch: {0}")]
    SecretReused(#[from] SecretEpochError),
    /// Construction itself refused, for a reason unrelated to the epoch.
    #[error("onion construction failed: {0}")]
    Construct(#[from] crate::orr::error::OrrError),
}

/// The label of the secret's binding digest, as ASCII bytes.
const SECRET_BINDING_LABEL: &[u8] = b"ocrypt:onion:v2:secret_epoch_binding";

/// Why a source onion secret could not be bound to an epoch.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SecretEpochError {
    /// The secret has already served a different epoch.
    ///
    /// RFC-0858 §3.3 and §Security Considerations: an adversary holding
    /// `source_onion_secret` "recomputes every ephemeral private key — the
    /// derivation is deterministic — and therefore every session key, of every
    /// message the source has ever sent", so the source "MUST rotate
    /// `source_onion_secret` per route epoch". This is the refusal that makes
    /// that MUST observable.
    #[error("source onion secret already served epoch {bound_epoch}, so it may not serve epoch {attempted_epoch}")]
    ReusedAcrossEpochs {
        /// The epoch this secret was first bound to.
        bound_epoch: u64,
        /// The epoch it was offered for now.
        attempted_epoch: u64,
    },
}

/// Records which epoch each source onion secret has served, and refuses to let
/// one secret serve two.
///
/// This **detects** a missing rotation; it does not perform one. A source still
/// has to draw a fresh secret per epoch, and this type's only claim is that a
/// secret it has seen in one epoch will not be accepted in another.
///
/// # What it stores, and why that is safe
///
/// A digest of the secret, never the secret. The digest is unkeyed because the
/// store is source-local: an adversary who can read it is already on the source
/// and can read the secret itself, so keying the digest would add a key to
/// protect against an attacker who has already won. Comparing digests in a
/// `HashMap` is not constant-time, and does not need to be — the only thing the
/// comparison's timing can reveal is which digest matched, which is the answer
/// the caller is about to be told anyway.
///
/// # What it does not guarantee
///
/// It is in memory, so it forgets on restart, and a source that restarts can
/// reuse a secret across an epoch boundary. RFC-0858 states a durability rule
/// for the route-nonce record in §2.1 and states **none** for this one, so this
/// type does not invent one: making the binding durable is the caller's
/// obligation, and until it is durable the check holds only within a process.
/// Stated here rather than left to be discovered.
#[derive(Clone, Debug, Default)]
pub struct SecretEpochBinding {
    /// Digest of the secret to the epoch it was first bound to.
    bound: std::collections::HashMap<[u8; 32], u64>,
}

impl SecretEpochBinding {
    /// An empty binding.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The digest a secret is recorded under.
    #[must_use]
    fn digest(secret: &[u8; 32]) -> [u8; 32] {
        let mut hasher = blake3::Hasher::new();
        hasher.update(SECRET_BINDING_LABEL);
        hasher.update(secret);
        *hasher.finalize().as_bytes()
    }

    /// Bind `secret` to `epoch`, refusing if it has already served another.
    ///
    /// Binding the same secret to the same epoch again is **not** an error: a
    /// source sends many messages in one epoch under one secret, and this is
    /// called once per construction.
    ///
    /// # Errors
    /// [`SecretEpochError::ReusedAcrossEpochs`] when this secret has already
    /// been bound to a different epoch.
    pub fn bind(&mut self, secret: &[u8; 32], epoch: u64) -> Result<(), SecretEpochError> {
        match self.bound.get(&Self::digest(secret)) {
            Some(&bound_epoch) if bound_epoch != epoch => {
                Err(SecretEpochError::ReusedAcrossEpochs {
                    bound_epoch,
                    attempted_epoch: epoch,
                })
            }
            Some(_) => Ok(()),
            None => {
                self.bound.insert(Self::digest(secret), epoch);
                Ok(())
            }
        }
    }

    /// The epoch this secret is bound to, if any.
    #[must_use]
    pub fn epoch_of(&self, secret: &[u8; 32]) -> Option<u64> {
        self.bound.get(&Self::digest(secret)).copied()
    }
}

/// Construct an onion, first checking that the plan is on the network's epoch.
///
/// [`construct`](crate::orr::onion::construct) is the pure form: it takes
/// `route_epoch` as a caller-supplied `u64` and cannot know whether that value
/// is the network's. This is the wired form, and it is the one a source that
/// holds a registry should call.
///
/// The comparison is **equality**, not "at least". `route_epoch` is baked into
/// the route id, and the route id is what every hop's AAD binds, so an epoch
/// that is merely *plausible* is not enough: §2.1 says the source MUST use the
/// network's **current** epoch, and a route whose `route_epoch` is not the
/// network's "would be invalid from the moment it is built".
///
/// A refusal is never converted into a construction. There is no fallback path
/// that builds the route anyway and lets a caller decide later.
///
/// # The order of the three checks, and why it is this order
///
/// The epoch is read first, because the other two checks are meaningless
/// without it. The plan's epoch is compared second, and the secret is bound
/// **third** — after the epoch check and before any key material is derived.
///
/// Binding before the epoch check would give a **refusal a side effect**: a plan
/// that was never constructed would still consume the secret's binding, and a
/// caller that retries the same plan would then be told its secret was reused
/// rather than that its epoch was wrong. Refusals here mutate nothing.
///
/// Binding after construction would derive ephemeral keys from a secret the RFC
/// forbids using in this epoch, and then refuse — which is the thing the gate
/// exists to prevent.
///
/// A construction that fails for an unrelated reason leaves the binding
/// recorded. That is deliberate: the secret was offered for that epoch, and the
/// conservative direction is to refuse more, never less.
pub fn construct_at(
    plan: &crate::orr::onion::SourcePlan<'_>,
    registry: &ClockRegistry,
    clock: ClockId,
    scope: &ScopeId,
    provided: &Provided,
    binding: &mut SecretEpochBinding,
) -> Result<crate::orr::onion::ConstructedOnion, ConstructionReadError> {
    let reading = registry.now(clock, scope, provided)?;
    if plan.route_epoch != reading.epoch {
        return Err(ConstructionReadError::EpochMismatch {
            planned: plan.route_epoch,
            network: reading.epoch,
        });
    }
    binding.bind(plan.source_onion_secret, reading.epoch)?;
    Ok(crate::orr::onion::construct(plan)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orr::onion::{HopPlan, SourcePlan};
    use crate::orr::route::{RotationConfig, RotationTrigger, RouteRotator};
    use crate::orr::types::{DiversityScores, TransportVector};
    use octo_time::clock::ClockRegistry;
    use octo_time::epoch::{NetworkEpochSource, NETWORK_EPOCH_CLOCK};
    use std::sync::Arc;

    fn scope() -> ScopeId {
        ScopeId::new(octo_scope::ScopeKind::MISSION, [0x42; 32])
    }

    fn agreeing(ms: u64) -> Arc<dyn Fn() -> Option<u64> + Send + Sync> {
        Arc::new(move || Some(ms))
    }

    /// With a consensus declared and an agreed observation present, the wired
    /// path produces a decision.
    #[test]
    fn the_wired_path_reads_the_epoch_and_decides() {
        let source = NetworkEpochSource::new(
            agreeing(10 * MIN_EPOCH_LENGTH_MS),
            MIN_EPOCH_LENGTH_MS,
            5,
            MIN_EPOCH_LENGTH_MS,
        )
        .expect("at the minimum");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");

        let mut rotator = RouteRotator::new(RotationConfig {
            trigger: RotationTrigger::TimeBased,
            interval: 2,
            ..RotationConfig::default()
        });
        rotator.set_route([0x01; 32], 0);

        let provided = Provided {
            consensus: true,
            ..Provided::NOTHING
        };
        assert!(should_rotate_at(
            &rotator,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &provided
        )
        .expect("a consensus is declared"));
    }

    /// A refusal is not a decision: it must not become `false`.
    #[test]
    fn a_refusal_is_not_a_negative_decision() {
        let rotator = RouteRotator::new(RotationConfig {
            trigger: RotationTrigger::TimeBased,
            interval: 2,
            ..RotationConfig::default()
        });
        let registry = ClockRegistry::new();
        let err = should_rotate_at(
            &rotator,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &Provided::NOTHING,
        )
        .expect_err("no source is registered");
        assert!(matches!(
            err,
            RotationReadError::NoEpoch(ClockError::UnregisteredClock { .. })
        ));
    }

    // ---- The construction wire (§2.1) ----

    fn transport(seed: u8) -> TransportVector {
        TransportVector {
            transport_type: 3,
            domain_id: [seed; 32],
            priority: 7,
            bandwidth_class: 2,
            censorship_score: 4,
        }
    }

    /// A two-hop plan — the minimum route — on `epoch`.
    fn plan_on<'a>(
        epoch: u64,
        secret: &'a [u8; 32],
        nonce: &'a [u8; 32],
        hops: &'a [HopPlan],
        scores: &'a [DiversityScores],
    ) -> SourcePlan<'a> {
        SourcePlan {
            source_onion_secret: secret,
            mission_id: &[0u8; 32],
            route_epoch: epoch,
            construction_timestamp: 20260527,
            route_nonce: nonce,
            hops,
            entry_gateway: &[1u8; 32],
            exit_gateway: &[4u8; 32],
            destination_gateway: &[5u8; 32],
            destination_static_public: &[9u8; 32],
            payload: b"payload",
            counter: 0,
            diversity_scores: scores,
        }
    }

    fn two_hops() -> Vec<HopPlan> {
        vec![
            HopPlan {
                relay_gateway: [2u8; 32],
                relay_static_public: [0x11u8; 32],
                transport: transport(0xD1),
            },
            HopPlan {
                relay_gateway: [3u8; 32],
                relay_static_public: [0x33u8; 32],
                transport: transport(0xD2),
            },
        ]
    }

    /// A registry whose time-derived source **reports** `epoch`.
    ///
    /// The series starts at 1, so reporting epoch `e` means `e - 1` elapsed
    /// epoch lengths. Callers assert against the reported epoch, not the
    /// elapsed count.
    fn registry_reading_epoch(epoch: u64) -> ClockRegistry {
        let source = NetworkEpochSource::new(
            agreeing((epoch - 1) * MIN_EPOCH_LENGTH_MS),
            MIN_EPOCH_LENGTH_MS,
            5,
            MIN_EPOCH_LENGTH_MS,
        )
        .expect("at the minimum");
        let registry = ClockRegistry::new();
        registry.register(Arc::new(source)).expect("registers");
        registry
    }

    const CONSENSUS: Provided = Provided {
        consensus: true,
        ..Provided::NOTHING
    };

    /// §2.1: a source that cannot learn the network's epoch MUST NOT construct.
    #[test]
    fn a_route_is_not_constructed_without_the_networks_epoch() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);

        let registry = ClockRegistry::new();
        let mut binding = SecretEpochBinding::new();
        let err = construct_at(
            &plan,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &Provided::NOTHING,
            &mut binding,
        )
        .expect_err("no source is registered");
        assert!(
            matches!(
                err,
                ConstructionReadError::NoEpoch(ClockError::UnregisteredClock { .. })
            ),
            "expected NoEpoch, got {err:?}"
        );
        assert_eq!(
            binding.epoch_of(&secret),
            None,
            "an unreadable epoch must not bind the secret to anything"
        );
    }

    /// §2.1: a locally invented epoch is refused, and refused before any key
    /// material is derived from it.
    ///
    /// The **same** binding is carried across both calls on purpose. If the
    /// secret were bound before the epoch check, the second call would answer
    /// `SecretReused` rather than `EpochMismatch`, because the first call would
    /// have bound the secret to an epoch the plan was refused for. Asserting
    /// `EpochMismatch` twice is what pins the documented order.
    #[test]
    fn a_plan_on_a_locally_invented_epoch_is_refused() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let registry = registry_reading_epoch(10);
        let mut binding = SecretEpochBinding::new();

        // A future epoch — invented, and one no relay will agree with.
        let plan = plan_on(11, &secret, &nonce, &hops, &scores);
        assert_eq!(
            construct_at(
                &plan,
                &registry,
                NETWORK_EPOCH_CLOCK,
                &scope(),
                &CONSENSUS,
                &mut binding
            )
            .expect_err("epoch 11 is not the network's"),
            ConstructionReadError::EpochMismatch {
                planned: 11,
                network: 10
            }
        );

        // A past epoch — expired on arrival. Refused in the same direction, so
        // "at least" is not an admissible reading of §2.1's "current".
        let plan = plan_on(9, &secret, &nonce, &hops, &scores);
        assert_eq!(
            construct_at(
                &plan,
                &registry,
                NETWORK_EPOCH_CLOCK,
                &scope(),
                &CONSENSUS,
                &mut binding
            )
            .expect_err("epoch 9 is not the network's"),
            ConstructionReadError::EpochMismatch {
                planned: 9,
                network: 10
            }
        );

        assert_eq!(
            binding.epoch_of(&secret),
            None,
            "a plan refused for its epoch must not bind the secret either"
        );
    }

    /// With a consensus declared and the plan on the network's epoch, the wired
    /// path constructs, and the epoch that reaches the route is the network's.
    #[test]
    fn a_plan_on_the_networks_epoch_is_constructed() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let registry = registry_reading_epoch(10);
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);
        let mut binding = SecretEpochBinding::new();

        let built = construct_at(
            &plan,
            &registry,
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect("the plan is on the network's epoch");
        assert_eq!(built.route.route_epoch, 10);
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    // ---- The chain-height source ----

    // ---- The secret's epoch binding (§3.3) ----

    /// A source sends many messages in one epoch under one secret, so binding
    /// the same secret to the same epoch again is not a violation.
    #[test]
    fn one_secret_may_serve_many_messages_in_one_epoch() {
        let secret = [0xC3u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&secret, 10).expect("first binding");
        binding
            .bind(&secret, 10)
            .expect("the same secret in the same epoch");
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    /// §3.3: the source MUST rotate `source_onion_secret` per route epoch.
    #[test]
    fn a_secret_may_not_serve_two_epochs() {
        let secret = [0xC3u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&secret, 10).expect("first binding");
        assert_eq!(
            binding
                .bind(&secret, 11)
                .expect_err("rotation per epoch is a MUST"),
            SecretEpochError::ReusedAcrossEpochs {
                bound_epoch: 10,
                attempted_epoch: 11
            }
        );
        // The refusal leaves the recorded binding intact.
        assert_eq!(binding.epoch_of(&secret), Some(10));
    }

    /// A rotated secret is accepted in the next epoch — the gate refuses reuse,
    /// it does not freeze the source.
    #[test]
    fn a_rotated_secret_serves_the_next_epoch() {
        let first = [0xC3u8; 32];
        let second = [0xD4u8; 32];
        let mut binding = SecretEpochBinding::new();
        binding.bind(&first, 10).expect("epoch 10");
        binding
            .bind(&second, 11)
            .expect("a fresh secret in epoch 11");
        assert_eq!(binding.epoch_of(&first), Some(10));
        assert_eq!(binding.epoch_of(&second), Some(11));
    }

    /// The binding is not a standalone store that a caller may forget: the wired
    /// path refuses a secret that already served an earlier epoch.
    #[test]
    fn the_wired_path_refuses_a_secret_that_already_served_another_epoch() {
        let secret = [0xC3u8; 32];
        let nonce = [0x7eu8; 32];
        let hops = two_hops();
        let scores = [DiversityScores::default(); 2];
        let mut binding = SecretEpochBinding::new();

        // Epoch 10: the secret serves, and is bound.
        let plan = plan_on(10, &secret, &nonce, &hops, &scores);
        construct_at(
            &plan,
            &registry_reading_epoch(10),
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect("epoch 10");

        // Epoch 11: the same secret is offered again, and is refused.
        let plan = plan_on(11, &secret, &nonce, &hops, &scores);
        let err = construct_at(
            &plan,
            &registry_reading_epoch(11),
            NETWORK_EPOCH_CLOCK,
            &scope(),
            &CONSENSUS,
            &mut binding,
        )
        .expect_err("the secret already served epoch 10");
        assert_eq!(
            err,
            ConstructionReadError::SecretReused(SecretEpochError::ReusedAcrossEpochs {
                bound_epoch: 10,
                attempted_epoch: 11
            })
        );
    }
}
