//! Mission Topology (RFC-0855 §5)

use octo_determin::dcs::dcs_serialize_struct;
use octo_ident::{
    EpochRetentionPolicyId, GovernanceModelId, MissionConfigError, MissionDescriptorFields,
    MissionParams,
};
use serde::{Deserialize, Serialize};

use crate::mon::governance::GovernanceModel;
use crate::mon::lifecycle::MissionState;
use crate::mon::mission_id::{MissionId, MissionType};

/// Topology models (RFC-0855 §5.1)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[repr(u16)]
pub enum TopologyModel {
    Mesh = 0x0001,
    Hierarchical = 0x0002,
    Star = 0x0003,
    Swarm = 0x0004,
    Ring = 0x0005,
    Hybrid = 0x0006,
}

/// Minimum participants per topology model.
pub fn min_participants_for_topology(model: TopologyModel) -> u32 {
    match model {
        TopologyModel::Mesh => 2,
        TopologyModel::Hierarchical => 3,
        TopologyModel::Star => 2,
        TopologyModel::Swarm => 5,
        TopologyModel::Ring => 3,
        TopologyModel::Hybrid => 2,
    }
}

/// Topology commitment for deterministic replay (RFC-0855 §5.2).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct TopologyCommitment {
    pub mission_id: MissionId,
    pub model: TopologyModel,
    pub participant_root: [u8; 32],
    pub route_root: [u8; 32],
    pub epoch: u64,
    pub commitment: [u8; 32],
}

impl TopologyCommitment {
    /// Compute commitment = BLAKE3-256(participant_root || route_root || epoch)
    pub fn compute(
        mission_id: MissionId,
        model: TopologyModel,
        participant_root: [u8; 32],
        route_root: [u8; 32],
        epoch: u64,
    ) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(&participant_root);
        hasher.update(&route_root);
        hasher.update(&epoch.to_be_bytes());
        let commitment = *hasher.finalize().as_bytes();
        Self {
            mission_id,
            model,
            participant_root,
            route_root,
            epoch,
            commitment,
        }
    }

    /// Render the topology commitment as ASCII or DOT
    /// graph output (Phase 11 G14 per RFC-0011-s
    /// §Substrate Mapping Table). Operates on the
    /// in-memory snapshot of the commitment; live
    /// topology-source adapter OUT OF SCOPE for Phase 11.
    /// Per-extension impl crates (Layer D) provide real
    /// topology-source adapters in follow-on missions.
    /// Deterministic across calls (no HashMap iteration,
    /// no randomness — `render_ascii` and `render_dot`
    /// iterate zero collections of any kind). REUSES
    /// `GraphFormat` enum from `mon::trust_graph`
    /// (Phase 1 0851p-a-trust-ux import); zero NEW
    /// types.
    pub fn render(
        &self,
        format: crate::mon::trust_graph::GraphFormat,
        depth: Option<u32>,
    ) -> String {
        match format {
            crate::mon::trust_graph::GraphFormat::Ascii => self.render_ascii(depth),
            crate::mon::trust_graph::GraphFormat::Dot => self.render_dot(depth),
        }
    }

    /// Private ASCII rendering helper for
    /// `TopologyCommitment::render`. Produces a single
    /// label line per RFC-0855 §5.1 topology-model
    /// field, followed by a `depth={N}` (or
    /// `depth=full`) footer line and an empty-topology
    /// stub marker line. The depth footer surfaces the
    /// `--depth` cap value in operator-visible output
    /// so the cap is never silently dropped (Phase 11
    /// trait-only dispatch does not depth-filter an
    /// in-memory snapshot; the value is forwarded for
    /// future Layer D live-topology adapters). The
    /// empty-state marker mirrors the Phase 1
    /// `TrustGraph::render_ascii` empty-state sentinel
    /// precedent. Deterministic across calls (no HashMap
    /// iteration, no randomness).
    fn render_ascii(&self, depth: Option<u32>) -> String {
        let label = format!(
            "topology mission_id={} model={:?} epoch={}\n",
            hex::encode(self.mission_id.to_canonical_bytes()),
            self.model,
            self.epoch,
        );
        let mut out = String::new();
        out.push_str(&label);
        let depth_footer = match depth {
            Some(d) => format!("depth={d}\n"),
            None => "depth=full\n".to_string(),
        };
        out.push_str(&depth_footer);
        out.push_str("(empty topology — live source adapter required for Phase 11)\n");
        out
    }

    /// Private DOT rendering helper for
    /// `TopologyCommitment::render`. Produces a
    /// `digraph G { ... }` block with deterministic
    /// `mission_id` key order. The depth footer and
    /// empty-topology marker are embedded as DOT
    /// comments INSIDE the digraph block so the output
    /// remains valid DOT (bypass `dot -Tpng` /
    /// `dot -Tsvg` to verify). The model label is
    /// DOT-escaped via `escape_dot` (mirrors the
    /// Phase 1 `TrustGraph::render_dot` convention at
    /// `mon::trust_graph::escape_dot`).
    fn render_dot(&self, depth: Option<u32>) -> String {
        let mut out = String::new();
        out.push_str("digraph G {\n");
        let depth_comment = match depth {
            Some(d) => format!("  // depth={d}\n"),
            None => "  // depth=full\n".to_string(),
        };
        out.push_str(&depth_comment);
        out.push_str("  // (empty topology — live source adapter required for Phase 11)\n");
        out.push_str(&format!(
            "  mission_{} [label=\"{}\"];\n",
            hex::encode(self.mission_id.to_canonical_bytes()),
            escape_dot(&format!("{:?}", self.model)),
        ));
        out.push_str("}\n");
        out
    }
}

/// DOT label escaper for `render_dot` — mirrors the
/// Phase 1 `mon::trust_graph::escape_dot` precedent
/// (RFC-0855 §Substrate-faithfulness escaping
/// convention). Replaces `\` and `"` to prevent
/// malformed DOT output for any future
/// `TopologyModel` variant with String fields.
fn escape_dot(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Mission descriptor flags (RFC-0855 §2.2)
pub const MISSION_FLAG_STEALTH: u64 = 0x0001;
pub const MISSION_FLAG_AUTO_RECOVER: u64 = 0x0002;
pub const MISSION_FLAG_PROOF_REQUIRED: u64 = 0x0004;
pub const MISSION_FLAG_EPHEMERAL: u64 = 0x0008;

/// Mission descriptor (RFC-0855 §2.2, amended by RFC-0985 §C6.3).
///
/// `retention_policy` is appended after `flags` so the descriptor carries the
/// retention policy the mission runs (RFC-0984 §R1).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct MissionDescriptor {
    pub mission_id: MissionId,
    pub descriptor_version: u64,
    pub mission_type: MissionType,
    pub creation_epoch: u64,
    pub governance_model: GovernanceModel,
    pub cryptographic_suite: u16,
    pub mission_root: [u8; 32],
    pub max_participants: u32,
    pub min_participants: u32,
    pub ttl_epochs: u64,
    pub flags: u64,
    pub retention_policy: u16,
}

impl MissionDescriptor {
    /// Serialize the descriptor as a DCS struct (RFC-0126).
    ///
    /// Fields in declaration order, raw big-endian values, field ids `1..=12`:
    ///
    /// | id | field | encoding |
    /// |----|-------|----------|
    /// | 1 | `mission_id` | 38 raw canonical bytes |
    /// | 2 | `descriptor_version` | u64 BE |
    /// | 3 | `mission_type` | u16 BE |
    /// | 4 | `creation_epoch` | u64 BE |
    /// | 5 | `governance_model` | u16 BE |
    /// | 6 | `cryptographic_suite` | u16 BE |
    /// | 7 | `mission_root` | 32 raw bytes |
    /// | 8 | `max_participants` | u32 BE |
    /// | 9 | `min_participants` | u32 BE |
    /// | 10 | `ttl_epochs` | u64 BE |
    /// | 11 | `flags` | u64 BE |
    /// | 12 | `retention_policy` | u16 BE |
    #[must_use]
    pub fn to_canonical_dcs_bytes(&self) -> Vec<u8> {
        let mission_id = self.mission_id.to_canonical_bytes();
        let descriptor_version = self.descriptor_version.to_be_bytes();
        let mission_type = (self.mission_type as u16).to_be_bytes();
        let creation_epoch = self.creation_epoch.to_be_bytes();
        let governance_model = (self.governance_model as u16).to_be_bytes();
        let cryptographic_suite = self.cryptographic_suite.to_be_bytes();
        let mission_root = self.mission_root;
        let max_participants = self.max_participants.to_be_bytes();
        let min_participants = self.min_participants.to_be_bytes();
        let ttl_epochs = self.ttl_epochs.to_be_bytes();
        let flags = self.flags.to_be_bytes();
        let retention_policy = self.retention_policy.to_be_bytes();
        dcs_serialize_struct(&[
            (1, &mission_id[..]),
            (2, &descriptor_version[..]),
            (3, &mission_type[..]),
            (4, &creation_epoch[..]),
            (5, &governance_model[..]),
            (6, &cryptographic_suite[..]),
            (7, &mission_root[..]),
            (8, &max_participants[..]),
            (9, &min_participants[..]),
            (10, &ttl_epochs[..]),
            (11, &flags[..]),
            (12, &retention_policy[..]),
        ])
        .unwrap_or_default()
    }

    /// Project the descriptor's chain-narrowable fields into [`MissionParams`]
    /// (RFC-0985 §C6.3).
    ///
    /// # Errors
    /// Returns [`MissionConfigError::MissingRetentionPolicy`] when the
    /// descriptor carries no retention policy.
    pub fn mission_params(&self) -> Result<MissionParams, MissionConfigError> {
        MissionParams::from_descriptor(self)
    }
}

impl MissionDescriptorFields for MissionDescriptor {
    fn retention_policy(&self) -> Option<EpochRetentionPolicyId> {
        Some(EpochRetentionPolicyId(self.retention_policy))
    }

    fn max_participants(&self) -> u32 {
        self.max_participants
    }

    fn ttl_epochs(&self) -> u64 {
        self.ttl_epochs
    }

    fn governance_model(&self) -> GovernanceModelId {
        GovernanceModelId(self.governance_model as u16)
    }
}

/// Mission state root (RFC-0855 §12.1)
#[derive(Clone, Debug, Serialize, Deserialize)]
#[repr(C)]
pub struct MissionStateRoot {
    pub mission_id: MissionId,
    pub state: MissionState,
    pub epoch: u64,
    pub state_root: [u8; 32],
    pub participant_root: [u8; 32],
    pub execution_root: [u8; 32],
    pub gossip_root: [u8; 32],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mon::mission_id::MissionId;

    fn test_settings() -> octo_ident::MissionDescriptorSettings {
        octo_ident::MissionDescriptorSettings::new(
            0x0001,
            0x0002,
            0x0001,
            10,
            2,
            100,
            0,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER,
        )
    }

    fn test_descriptor() -> MissionDescriptor {
        MissionDescriptor {
            mission_id: MissionId::new(1, &[0xAA; 32], 100, &[0xBB; 32], 1, &test_settings()),
            descriptor_version: 1,
            mission_type: MissionType::AiSwarm,
            creation_epoch: 100,
            governance_model: GovernanceModel::Dao,
            cryptographic_suite: 0x0001,
            mission_root: [0xCC; 32],
            max_participants: 10,
            min_participants: 2,
            ttl_epochs: 100,
            flags: 0x0004,
            retention_policy: 0x0002,
        }
    }

    #[test]
    fn test_topology_model_repr() {
        assert_eq!(TopologyModel::Mesh as u16, 0x0001);
        assert_eq!(TopologyModel::Hybrid as u16, 0x0006);
    }

    #[test]
    fn test_min_participants() {
        assert_eq!(min_participants_for_topology(TopologyModel::Mesh), 2);
        assert_eq!(
            min_participants_for_topology(TopologyModel::Hierarchical),
            3
        );
        assert_eq!(min_participants_for_topology(TopologyModel::Swarm), 5);
    }

    #[test]
    fn test_topology_commitment_deterministic() {
        let peer = [1u8; 32];
        let nonce = [2u8; 32];
        let mid = MissionId::new(1, &peer, 100, &nonce, 1, &test_settings());
        let tc1 = TopologyCommitment::compute(mid, TopologyModel::Mesh, [0xAA; 32], [0xBB; 32], 50);
        let tc2 = TopologyCommitment::compute(mid, TopologyModel::Mesh, [0xAA; 32], [0xBB; 32], 50);
        assert_eq!(tc1.commitment, tc2.commitment);
    }

    #[test]
    fn test_topology_commitment_different_roots() {
        let peer = [1u8; 32];
        let nonce = [2u8; 32];
        let mid = MissionId::new(1, &peer, 100, &nonce, 1, &test_settings());
        let tc1 = TopologyCommitment::compute(mid, TopologyModel::Mesh, [0xAA; 32], [0xBB; 32], 50);
        let tc2 = TopologyCommitment::compute(mid, TopologyModel::Mesh, [0xCC; 32], [0xBB; 32], 50);
        assert_ne!(tc1.commitment, tc2.commitment);
    }

    #[test]
    fn test_mission_flags() {
        assert_eq!(MISSION_FLAG_STEALTH, 0x0001);
        assert_eq!(MISSION_FLAG_EPHEMERAL, 0x0008);
    }

    #[test]
    fn test_descriptor_dcs_retention_policy_is_last_field() {
        let descriptor = test_descriptor();
        let bytes = descriptor.to_canonical_dcs_bytes();
        // The final field is field id 12 (u32 BE) followed by the u16 BE value.
        let field12 = [0x00, 0x00, 0x00, 0x0C];
        let tail = [0x00, 0x00, 0x00, 0x0C, 0x00, 0x02];
        assert!(
            bytes.ends_with(&tail),
            "descriptor DCS must end with field id 12 and retention policy 0x0002; tail bytes: {:?}",
            &bytes[bytes.len().saturating_sub(12)..]
        );
        // Field id 11 (`flags`) is the 8 bytes of flags preceded by its id,
        // immediately before field id 12.
        let field11_pos = bytes.len() - tail.len() - 8 - 4;
        assert_eq!(
            &bytes[field11_pos..field11_pos + 4],
            &[0x00, 0x00, 0x00, 0x0B]
        );
        assert_eq!(
            &bytes[field11_pos + 4..field11_pos + 12],
            descriptor.flags.to_be_bytes().as_slice()
        );
        assert_eq!(&bytes[field11_pos + 12..], &tail[..]);
        assert_eq!(&bytes[bytes.len() - 6..bytes.len() - 2], &field12[..]);
        assert!(bytes.ends_with(&[0x00, 0x02]));
    }

    #[test]
    fn test_descriptor_mission_params_reads_retention_policy() {
        let descriptor = test_descriptor();
        let params = descriptor.mission_params().unwrap();
        assert_eq!(params.retention_policy, EpochRetentionPolicyId(0x0002));
        assert_eq!(
            params.retention_policy,
            EpochRetentionPolicyId::DOCUMENT_HIGH_WATER
        );
        assert_eq!(params.max_participants, descriptor.max_participants);
        assert_eq!(params.ttl_epochs, descriptor.ttl_epochs);
        assert_eq!(params.governance_model, GovernanceModelId(0x0002));
    }

    struct NoPolicyDescriptor;

    impl MissionDescriptorFields for NoPolicyDescriptor {
        fn retention_policy(&self) -> Option<EpochRetentionPolicyId> {
            None
        }
        fn max_participants(&self) -> u32 {
            10
        }
        fn ttl_epochs(&self) -> u64 {
            100
        }
        fn governance_model(&self) -> GovernanceModelId {
            GovernanceModelId(0x0002)
        }
    }

    #[test]
    fn test_mission_params_refuses_descriptor_without_retention_policy() {
        assert_eq!(
            MissionParams::from_descriptor(&NoPolicyDescriptor),
            Err(MissionConfigError::MissingRetentionPolicy)
        );
    }

    // === Phase 11 G14 substrate tests (RFC-0011-s) ===

    fn phase11_mid() -> MissionId {
        let peer = [0u8; 32];
        let nonce = [0u8; 32];
        MissionId::new(1, &peer, 42, &nonce, 1, &test_settings())
    }

    fn phase11_commitment() -> TopologyCommitment {
        TopologyCommitment::compute(
            phase11_mid(),
            TopologyModel::Mesh,
            [0x11; 32],
            [0x22; 32],
            1234,
        )
    }

    #[test]
    fn tv_phase11_substrate_1_render_ascii_contains_label() {
        let tc = phase11_commitment();
        let out = tc.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        assert!(
            out.starts_with("topology mission_id="),
            "ascii render must start with `topology mission_id=`, got {out:?}"
        );
        assert!(out.contains("model=Mesh"));
        assert!(out.contains("epoch=1234"));
    }

    #[test]
    fn tv_phase11_substrate_2_render_dot_is_digraph() {
        let tc = phase11_commitment();
        let out = tc.render(crate::mon::trust_graph::GraphFormat::Dot, None);
        assert!(out.starts_with("digraph G {"));
        assert!(out.trim_end().ends_with('}'));
    }

    #[test]
    fn tv_phase11_substrate_3_render_deterministic_across_calls() {
        let tc1 = phase11_commitment();
        let tc2 = phase11_commitment();
        let ascii1 = tc1.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        let ascii2 = tc2.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        let dot1 = tc1.render(crate::mon::trust_graph::GraphFormat::Dot, None);
        let dot2 = tc2.render(crate::mon::trust_graph::GraphFormat::Dot, None);
        assert_eq!(ascii1, ascii2);
        assert_eq!(dot1, dot2);
    }

    #[test]
    fn tv_phase11_substrate_4_render_distinct_per_topology_model() {
        let peer = [0u8; 32];
        let nonce = [0u8; 32];
        let mid = MissionId::new(1, &peer, 42, &nonce, 1, &test_settings());
        let tc_mesh =
            TopologyCommitment::compute(mid, TopologyModel::Mesh, [0x11; 32], [0x22; 32], 1234);
        let tc_swarm =
            TopologyCommitment::compute(mid, TopologyModel::Swarm, [0x11; 32], [0x22; 32], 1234);
        let a_mesh = tc_mesh.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        let a_swarm = tc_swarm.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        assert!(
            a_mesh.contains("model=Mesh"),
            "mesh render must label model=Mesh"
        );
        assert!(
            a_swarm.contains("model=Swarm"),
            "swarm render must label model=Swarm"
        );
    }

    // tv_phase11_substrate_5: render_ascii body contains
    // `depth={N}` footer when `depth=Some(N)` (R3.5
    // substrate contract per RFC-0011-s
    // §Substrate-faithfulness). Closes R3 MAJOR-1
    // (Phase 10 R3 MAJOR-1 lesson) by verifying the
    // body contract at the substrate layer (not just
    // `is_ok()` at the dispatch layer).
    #[test]
    fn tv_phase11_substrate_5_render_ascii_depth_footer_in_body() {
        let tc = phase11_commitment();
        let out_some = tc.render(crate::mon::trust_graph::GraphFormat::Ascii, Some(5));
        let out_none = tc.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        assert!(
            out_some.contains("depth=5"),
            "ascii render with depth=Some(5) must contain `depth=5` footer, got {out_some:?}"
        );
        assert!(
            out_none.contains("depth=full"),
            "ascii render with depth=None must contain `depth=full` footer, got {out_none:?}"
        );
    }

    // tv_phase11_substrate_6: render_dot body contains
    // `// depth=N` comment INSIDE the digraph block so
    // output remains valid DOT. The depth comment must
    // appear BEFORE the closing `}` (R3.5 substrate
    // contract; closes R3 bugs MINOR-1 DOT contamination
    // regression that appended depth after the closing
    // brace, breaking `dot -Tpng` / `dot -Tsvg`).
    #[test]
    fn tv_phase11_substrate_6_render_dot_depth_comment_inside_digraph() {
        let tc = phase11_commitment();
        let out_some = tc.render(crate::mon::trust_graph::GraphFormat::Dot, Some(5));
        let out_none = tc.render(crate::mon::trust_graph::GraphFormat::Dot, None);
        assert!(
            out_some.starts_with("digraph G {"),
            "dot render must start with `digraph G {{`, got {out_some:?}"
        );
        assert!(
            out_some.contains("// depth=5"),
            "dot render with depth=Some(5) must contain `// depth=5` comment, got {out_some:?}"
        );
        assert!(
            out_none.contains("// depth=full"),
            "dot render with depth=None must contain `// depth=full` comment, got {out_none:?}"
        );
        // Closing brace MUST come after the depth comment
        // (DOT contamination regression guard: R3.5
        // appended the comment INSIDE the digraph block,
        // not after the closing brace).
        let brace_pos = out_some.rfind('}').unwrap();
        let comment_pos = out_some.find("// depth=5").unwrap();
        assert!(
            comment_pos < brace_pos,
            "depth comment must appear BEFORE closing brace, got brace at {brace_pos} comment at {comment_pos}"
        );
    }

    // tv_phase11_substrate_7: render_ascii body contains
    // empty-topology stub marker line (R3.5 substrate
    // contract; mirrors Phase 1 TrustGraph::render_ascii
    // empty-state sentinel precedent).
    #[test]
    fn tv_phase11_substrate_7_render_ascii_empty_topology_marker() {
        let tc = phase11_commitment();
        let out = tc.render(crate::mon::trust_graph::GraphFormat::Ascii, None);
        assert!(
            out.contains("empty topology"),
            "ascii render must contain empty-topology marker, got {out:?}"
        );
    }

    // tv_phase11_substrate_8: render_dot body contains
    // empty-topology marker as a DOT comment inside the
    // digraph (R3.5 substrate contract; mirrors
    // tv_phase11_substrate_6 regression guard for the
    // empty marker position).
    #[test]
    fn tv_phase11_substrate_8_render_dot_empty_topology_marker_as_comment() {
        let tc = phase11_commitment();
        let out = tc.render(crate::mon::trust_graph::GraphFormat::Dot, None);
        assert!(
            out.contains("// (empty topology"),
            "dot render must contain `// (empty topology ...)` comment, got {out:?}"
        );
        let brace_pos = out.rfind('}').unwrap();
        let comment_pos = out.find("// (empty topology").unwrap();
        assert!(
            comment_pos < brace_pos,
            "empty marker comment must appear BEFORE closing brace, got brace at {brace_pos} comment at {comment_pos}"
        );
    }
}
