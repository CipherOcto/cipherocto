//! The post-apply observer hook.
//!
//! A reader that has just applied rows from a peer holds state it did not hold
//! before, and some obligations attach to **what a node holds** rather than to
//! what it wrote. RFC-0957-A2's R19 is one: a peer that holds a revocation it
//! cannot attribute must report it. The rows that arrive over the row channel
//! are applied by the **substrate** and never pass through a registry's
//! `revoke()`, so a registry has no way to learn that rows arrived.
//!
//! This trait is that seam. It is deliberately generic and knows nothing about
//! revocations, registries or attribution: `octo-sync` is Layer B and must not
//! depend on the Layer C crate that owns the obligation. A composition root —
//! the one place that holds both — registers an implementation.
//!
//! # Why the observer runs after the apply, and why an error is not swallowed
//!
//! The rows are already applied when the observer runs; refusing the apply
//! would be a lie about what this node holds. So an observer's failure is
//! reported as an **error on the apply call**, and the rows stay applied. The
//! point is that the failure is loud: a node that cannot discharge an
//! obligation about the rows it holds must not look as though it did.

use std::sync::Arc;

/// Called after a reader has applied rows from a peer.
pub trait AppliedRowsObserver: Send + Sync {
    /// The set of rows this node holds has just changed.
    ///
    /// # Errors
    ///
    /// Returns why the observation could not be made. The caller surfaces it as
    /// an error on the apply that triggered it; the rows remain applied.
    fn on_rows_applied(&self) -> Result<(), String>;
}

/// A handle a composition root can hold and register.
pub type AppliedRowsObserverHandle = Arc<dyn AppliedRowsObserver>;
