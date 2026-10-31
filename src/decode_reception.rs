// Copyright (c) 2025 Shenghao Yang. All rights reserved.
// Licensed under the MIT License. See LICENSE-MIT for details.

//! Decode reception cases: which packets the decoder sees, and in what order.
//!
//! See `docs/test_reports/doc-benchmark.tex` (§ Execution of Codecs):
//! - **Systematic** — the \(K\) systematic symbols in ascending order
//! - **Loss in order** — ordered coded stream with a random subset erased
//! - **Repair loss in order** — repair symbols only, random subset erased, in order
//! - **Shuffle** — full (or sufficient) coded pool in random order

use fountain_engine::traits::CodeScheme;
use fountain_engine::types::{CodeParams, CodeType};
use rand::Rng;
use serde::{Deserialize, Serialize};

/// Default Bernoulli / fraction of packets erased for loss reception cases.
pub const DEFAULT_ERASURE_FRACTION: f64 = 0.1;

/// How coded packets are selected and ordered before they reach the decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum DecodeReception {
    /// Deliver exactly the \(K\) systematic symbols (indices `0..K`) in order.
    Systematic,
    /// Ordered systematic+repair pool; randomly erase a fraction; keep survivor order.
    LossInOrder,
    /// Repair symbols only; randomly erase a fraction; keep survivor order.
    RepairLossInOrder,
    /// Full (or sufficient) coded pool, randomly permuted.
    Shuffle,
}

impl DecodeReception {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Systematic => "systematic",
            Self::LossInOrder => "loss-in-order",
            Self::RepairLossInOrder => "repair-loss-in-order",
            Self::Shuffle => "shuffle",
        }
    }

    /// Parse CLI / label tokens (`systematic`, `loss-in-order`, `repair-loss-in-order`, `shuffle`).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "systematic" | "sys" | "all-systematic" => Some(Self::Systematic),
            "loss-in-order" | "loss_in_order" | "loss" | "in-order" | "in_order" => {
                Some(Self::LossInOrder)
            }
            "repair-loss-in-order"
            | "repair_loss_in_order"
            | "repair-loss"
            | "loss-repair-only"
            | "repairs-only" => Some(Self::RepairLossInOrder),
            "shuffle" | "shuffled" | "random-order" => Some(Self::Shuffle),
            _ => None,
        }
    }

    /// All methodology cases, in documentation order.
    #[must_use]
    pub fn all() -> [Self; 4] {
        [
            Self::Systematic,
            Self::LossInOrder,
            Self::RepairLossInOrder,
            Self::Shuffle,
        ]
    }
}

impl std::fmt::Display for DecodeReception {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl Default for DecodeReception {
    /// Matches the historical engine-only harness (shuffle the coded pool).
    fn default() -> Self {
        Self::Shuffle
    }
}

/// Ordered encode pool: systematic `0..source_k` plus repair after `num_total`,
/// or repair-only when the scheme is not systematic.
#[must_use]
pub fn ordered_coded_pool_from_params(
    params: &CodeParams,
    source_k: usize,
    num_coded: usize,
    systematic: bool,
) -> Vec<usize> {
    if systematic {
        let mut ids: Vec<usize> = (0..source_k).collect();
        let repair = num_coded.saturating_sub(source_k);
        ids.extend(params.num_total()..params.num_total() + repair);
        ids
    } else {
        (params.num_total()..params.num_total() + num_coded).collect()
    }
}

/// Ordered encode pool from a [`CodeScheme`].
#[must_use]
pub fn ordered_coded_pool<C: CodeScheme>(
    scheme: &C,
    source_k: usize,
    num_coded: usize,
) -> Vec<usize> {
    let params = scheme.get_params();
    let systematic = scheme.code_type() == CodeType::Systematic;
    ordered_coded_pool_from_params(&params, source_k, num_coded, systematic)
}

/// Packet IDs to encode for a reception case.
///
/// - **Systematic** — only `0..source_k` (or the first `source_k` of the ordered
///   pool for non-systematic schemes)
/// - **Loss in order / Shuffle** — full ordered pool of size `num_coded`
#[must_use]
pub fn encode_ids_for_reception<C: CodeScheme>(
    scheme: &C,
    source_k: usize,
    num_coded: usize,
    case: DecodeReception,
) -> Vec<usize> {
    let pool = ordered_coded_pool(scheme, source_k, num_coded);
    match case {
        DecodeReception::Systematic => pool.into_iter().take(source_k).collect(),
        DecodeReception::LossInOrder
        | DecodeReception::RepairLossInOrder
        | DecodeReception::Shuffle => pool,
    }
}

/// Minimum repair count so that `erasure_fraction` random loss still leaves at least `source_k`
/// repair symbols (for [`DecodeReception::RepairLossInOrder`]).
#[must_use]
pub fn min_repair_count_after_loss(source_k: usize, erasure_fraction: f64) -> usize {
    let fraction = erasure_fraction.clamp(0.0, 0.95);
    if fraction <= 0.0 {
        return source_k;
    }
    ((source_k as f64) / (1.0 - fraction)).ceil() as usize
}

/// Coded pool size for a reception case (may exceed the base overhead budget).
///
/// For [`DecodeReception::RepairLossInOrder`], `base_num_coded` is treated as the
/// **repair** count (systematics are encoded in the pool but not delivered). With
/// the default overhead \(3/2\), that is \(1.5K\) repairs beyond \(K\) systematic
/// packets, so the total pool is \(K + 1.5K = 2.5K\). The count is also floored at
/// [`min_repair_count_after_loss`] so a random `erasure_fraction` still leaves
/// enough repair survivors.
#[must_use]
pub fn num_coded_for_reception(
    source_k: usize,
    base_num_coded: usize,
    case: DecodeReception,
    erasure_fraction: f64,
) -> usize {
    match case {
        DecodeReception::RepairLossInOrder => {
            let repairs =
                base_num_coded.max(min_repair_count_after_loss(source_k, erasure_fraction));
            source_k.saturating_add(repairs)
        }
        _ => base_num_coded,
    }
}

/// Apply random erasures while preserving relative order.
///
/// Drops about `erasure_fraction * len` packets (capped so at least `min_keep`
/// survivors remain when the pool is large enough).
#[must_use]
pub fn apply_random_loss_in_order(
    ordered_ids: &[usize],
    min_keep: usize,
    erasure_fraction: f64,
    rng: &mut impl Rng,
) -> Vec<usize> {
    if ordered_ids.is_empty() {
        return Vec::new();
    }
    let fraction = erasure_fraction.clamp(0.0, 0.95);
    let max_drops = ordered_ids.len().saturating_sub(min_keep);
    let target_drops = ((ordered_ids.len() as f64) * fraction).floor() as usize;
    let n_drops = target_drops.min(max_drops);
    if n_drops == 0 {
        return ordered_ids.to_vec();
    }

    let mut drop_flags = vec![false; ordered_ids.len()];
    let mut dropped = 0usize;
    while dropped < n_drops {
        let i = rng.gen_range(0..ordered_ids.len());
        if !drop_flags[i] {
            drop_flags[i] = true;
            dropped += 1;
        }
    }
    ordered_ids
        .iter()
        .copied()
        .enumerate()
        .filter(|(i, _)| !drop_flags[*i])
        .map(|(_, id)| id)
        .collect()
}

/// Decode delivery order / subset derived from the encode list.
#[must_use]
pub fn decode_ids_for_reception(
    encode_ids: &[usize],
    source_k: usize,
    case: DecodeReception,
    erasure_fraction: f64,
    rng: &mut impl Rng,
) -> Vec<usize> {
    match case {
        DecodeReception::Systematic => encode_ids.to_vec(),
        DecodeReception::LossInOrder => {
            apply_random_loss_in_order(encode_ids, source_k, erasure_fraction, rng)
        }
        DecodeReception::RepairLossInOrder => {
            let repair_ids = if encode_ids.len() > source_k {
                &encode_ids[source_k..]
            } else {
                encode_ids
            };
            apply_random_loss_in_order(repair_ids, source_k, erasure_fraction, rng)
        }
        DecodeReception::Shuffle => {
            let mut ids = encode_ids.to_vec();
            use rand::seq::SliceRandom;
            ids.shuffle(rng);
            ids
        }
    }
}

/// Build encode + decode ID lists for one trial.
#[must_use]
pub fn reception_id_lists<C: CodeScheme>(
    scheme: &C,
    source_k: usize,
    num_coded: usize,
    case: DecodeReception,
    erasure_fraction: f64,
    rng: &mut impl Rng,
) -> (Vec<usize>, Vec<usize>) {
    let encode_ids = encode_ids_for_reception(scheme, source_k, num_coded, case);
    let decode_ids = decode_ids_for_reception(&encode_ids, source_k, case, erasure_fraction, rng);
    (encode_ids, decode_ids)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rand::SeedableRng;
    use rand::rngs::StdRng;

    #[test]
    fn parse_aliases() {
        assert_eq!(
            DecodeReception::parse("sys"),
            Some(DecodeReception::Systematic)
        );
        assert_eq!(
            DecodeReception::parse("loss_in_order"),
            Some(DecodeReception::LossInOrder)
        );
        assert_eq!(
            DecodeReception::parse("repair-loss-in-order"),
            Some(DecodeReception::RepairLossInOrder)
        );
        assert_eq!(
            DecodeReception::parse("shuffle"),
            Some(DecodeReception::Shuffle)
        );
        assert!(DecodeReception::parse("nope").is_none());
    }

    #[test]
    fn repair_loss_pool_uses_overhead_as_repair_count() {
        let k = 100;
        let base = k * 3 / 2; // default overhead 3/2 → 150
        let n = num_coded_for_reception(k, base, DecodeReception::RepairLossInOrder, 0.1);
        // 1.5K repairs beyond K systematics (min-after-loss ≈ 112 < 150).
        assert_eq!(n, k + base);
        assert_eq!(n, 250);
    }

    #[test]
    fn repair_loss_excludes_systematic_and_applies_loss() {
        let ordered: Vec<usize> = (0..30).collect();
        let mut rng = StdRng::seed_from_u64(99);
        let delivered = decode_ids_for_reception(
            &ordered,
            10,
            DecodeReception::RepairLossInOrder,
            0.5,
            &mut rng,
        );
        assert!(delivered.iter().all(|&id| id >= 10));
        assert!(delivered.len() >= 10);
        assert!(delivered.len() <= 20);
        let mut last = None;
        for &id in &delivered {
            if let Some(prev) = last {
                assert!(id > prev);
            }
            last = Some(id);
        }
    }

    #[test]
    fn loss_keeps_order_and_min_count() {
        let ordered: Vec<usize> = (0..20).collect();
        let mut rng = StdRng::seed_from_u64(42);
        let kept = apply_random_loss_in_order(&ordered, 10, 0.5, &mut rng);
        assert!(kept.len() >= 10);
        assert!(kept.len() < ordered.len());
        // survivors preserve relative order
        let mut last = None;
        for &id in &kept {
            if let Some(prev) = last {
                assert!(id > prev);
            }
            last = Some(id);
        }
    }

    #[test]
    fn shuffle_permutes() {
        let ordered: Vec<usize> = (0..50).collect();
        let mut rng = StdRng::seed_from_u64(7);
        let shuffled =
            decode_ids_for_reception(&ordered, 10, DecodeReception::Shuffle, 0.0, &mut rng);
        assert_eq!(shuffled.len(), ordered.len());
        let mut sorted = shuffled.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, ordered);
        assert_ne!(shuffled, ordered);
    }
}
