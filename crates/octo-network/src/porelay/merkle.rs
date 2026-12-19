//! Shared Merkle construction (RFC-0860 §3)
//!
//! Leaves are sorted lexicographically; an internal node is
//! `BLAKE3-256("ocrelay:merkle:node" || left || right)`; an unpaired
//! leaf is promoted unchanged; an empty tree has the 32-zero-byte root.

/// Compute the RFC-0860 §3 Merkle root over `leaves`.
pub fn merkle_root(leaves: &[[u8; 32]]) -> [u8; 32] {
    if leaves.is_empty() {
        return [0u8; 32];
    }
    let mut level: Vec<[u8; 32]> = leaves.to_vec();
    level.sort_unstable();
    while level.len() > 1 {
        let mut next = Vec::with_capacity(level.len().div_ceil(2));
        let mut i = 0;
        while i + 1 < level.len() {
            let mut hasher = blake3::Hasher::new();
            hasher.update(b"ocrelay:merkle:node");
            hasher.update(&level[i]);
            hasher.update(&level[i + 1]);
            next.push(*hasher.finalize().as_bytes());
            i += 2;
        }
        if i < level.len() {
            next.push(level[i]);
        }
        level = next;
    }
    level[0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_tree_root_is_zero() {
        assert_eq!(merkle_root(&[]), [0u8; 32]);
    }

    #[test]
    fn single_leaf_is_root() {
        let leaf = [0x11u8; 32];
        assert_eq!(merkle_root(&[leaf]), leaf);
    }

    #[test]
    fn root_is_order_independent() {
        let a = [0x01u8; 32];
        let b = [0x02u8; 32];
        let c = [0x03u8; 32];
        assert_eq!(merkle_root(&[a, b, c]), merkle_root(&[c, a, b]));
    }

    #[test]
    fn internal_node_is_domain_separated() {
        let a = [0x01u8; 32];
        let b = [0x02u8; 32];
        let mut hasher = blake3::Hasher::new();
        hasher.update(b"ocrelay:merkle:node");
        hasher.update(&a);
        hasher.update(&b);
        assert_eq!(merkle_root(&[a, b]), *hasher.finalize().as_bytes());
    }
}
