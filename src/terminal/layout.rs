use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Maximum allowed nesting depth for a `TerminalLayout` tree.
pub const MAX_LAYOUT_DEPTH: usize = 8;
/// Maximum allowed number of terminal leaves in a `TerminalLayout` (or workspace).
pub const MAX_LAYOUT_TERMINALS: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum TerminalLayout {
    /// A single terminal leaf node (by index)
    Terminal(usize),
    /// A horizontal split (left-to-right)
    Horizontal {
        splits: Vec<TerminalLayout>,
        weights: Vec<f32>,
    },
    /// A vertical split (top-to-bottom)
    Vertical {
        splits: Vec<TerminalLayout>,
        weights: Vec<f32>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveDirection {
    Up,
    Down,
    Left,
    Right,
}

enum NavigationResult {
    FoundTarget,
    FoundNewFocus(usize),
    NotFound,
}

impl TerminalLayout {
    /// Get the first terminal ID in the layout (depth-first).
    pub fn first_leaf(&self) -> usize {
        match self {
            TerminalLayout::Terminal(id) => *id,
            TerminalLayout::Horizontal { splits, .. } | TerminalLayout::Vertical { splits, .. } => {
                splits.first().map(|s| s.first_leaf()).unwrap_or(0)
            }
        }
    }

    /// Get the last terminal ID in the layout (depth-first).
    pub fn last_leaf(&self) -> usize {
        match self {
            TerminalLayout::Terminal(id) => *id,
            TerminalLayout::Horizontal { splits, .. } | TerminalLayout::Vertical { splits, .. } => {
                splits.last().map(|s| s.last_leaf()).unwrap_or(0)
            }
        }
    }

    /// Navigate focus from `target_id` in `direction`.
    pub fn navigate(&self, target_id: usize, direction: MoveDirection) -> Option<usize> {
        match self.navigate_internal(target_id, direction) {
            NavigationResult::FoundNewFocus(id) => Some(id),
            _ => None,
        }
    }

    fn navigate_internal(&self, target_id: usize, direction: MoveDirection) -> NavigationResult {
        match self {
            TerminalLayout::Terminal(id) => {
                if *id == target_id {
                    NavigationResult::FoundTarget
                } else {
                    NavigationResult::NotFound
                }
            }
            TerminalLayout::Horizontal { splits, .. } => {
                for (i, split) in splits.iter().enumerate() {
                    match split.navigate_internal(target_id, direction) {
                        NavigationResult::FoundNewFocus(id) => {
                            return NavigationResult::FoundNewFocus(id)
                        }
                        NavigationResult::FoundTarget => {
                            // We found the target in this split. Can we move?
                            match direction {
                                MoveDirection::Left if i > 0 => {
                                    return NavigationResult::FoundNewFocus(
                                        splits[i - 1].last_leaf(),
                                    );
                                }
                                MoveDirection::Right if i < splits.len() - 1 => {
                                    return NavigationResult::FoundNewFocus(
                                        splits[i + 1].first_leaf(),
                                    );
                                }
                                _ => return NavigationResult::FoundTarget, // Hit boundary
                            }
                        }
                        NavigationResult::NotFound => continue,
                    }
                }
                NavigationResult::NotFound
            }
            TerminalLayout::Vertical { splits, .. } => {
                for (i, split) in splits.iter().enumerate() {
                    match split.navigate_internal(target_id, direction) {
                        NavigationResult::FoundNewFocus(id) => {
                            return NavigationResult::FoundNewFocus(id)
                        }
                        NavigationResult::FoundTarget => match direction {
                            MoveDirection::Up if i > 0 => {
                                return NavigationResult::FoundNewFocus(splits[i - 1].last_leaf());
                            }
                            MoveDirection::Down if i < splits.len() - 1 => {
                                return NavigationResult::FoundNewFocus(splits[i + 1].first_leaf());
                            }
                            _ => return NavigationResult::FoundTarget,
                        },
                        NavigationResult::NotFound => continue,
                    }
                }
                NavigationResult::NotFound
            }
        }
    }

    /// Split the pane containing `target_id` with a new terminal `new_id`.
    /// Returns true if successful.
    pub fn split(&mut self, target_id: usize, new_id: usize, direction: Direction) -> bool {
        match self {
            TerminalLayout::Terminal(id) => {
                if *id == target_id {
                    let old_leaf = TerminalLayout::Terminal(*id);
                    let new_leaf = TerminalLayout::Terminal(new_id);

                    *self = match direction {
                        Direction::Horizontal => TerminalLayout::Horizontal {
                            splits: vec![old_leaf, new_leaf],
                            weights: vec![0.5, 0.5],
                        },
                        Direction::Vertical => TerminalLayout::Vertical {
                            splits: vec![old_leaf, new_leaf],
                            weights: vec![0.5, 0.5],
                        },
                    };
                    return true;
                }
                false
            }
            TerminalLayout::Horizontal { splits, .. } => {
                for split in splits.iter_mut() {
                    if split.split(target_id, new_id, direction) {
                        return true;
                    }
                }
                false
            }
            TerminalLayout::Vertical { splits, .. } => {
                for split in splits.iter_mut() {
                    if split.split(target_id, new_id, direction) {
                        return true;
                    }
                }
                false
            }
        }
    }

    /// Split the pane containing `target_id` with an existing layout subtree.
    /// The `insert_before` flag determines if the new layout goes before (left/top) or after (right/bottom).
    /// Returns true if successful.
    pub fn split_with_layout(
        &mut self,
        target_id: usize,
        new_layout: TerminalLayout,
        direction: Direction,
        insert_before: bool,
    ) -> bool {
        match self {
            TerminalLayout::Terminal(id) => {
                if *id == target_id {
                    let old_leaf = TerminalLayout::Terminal(*id);
                    let (first, second) = if insert_before {
                        (new_layout, old_leaf)
                    } else {
                        (old_leaf, new_layout)
                    };

                    *self = match direction {
                        Direction::Horizontal => TerminalLayout::Horizontal {
                            splits: vec![first, second],
                            weights: vec![0.5, 0.5],
                        },
                        Direction::Vertical => TerminalLayout::Vertical {
                            splits: vec![first, second],
                            weights: vec![0.5, 0.5],
                        },
                    };
                    return true;
                }
                false
            }
            TerminalLayout::Horizontal { splits, .. } | TerminalLayout::Vertical { splits, .. } => {
                for split in splits.iter_mut() {
                    if split.split_with_layout(
                        target_id,
                        new_layout.clone(),
                        direction,
                        insert_before,
                    ) {
                        return true;
                    }
                }
                false
            }
        }
    }

    /// Collect all terminal IDs in the layout.
    pub fn collect_leaves(&self) -> Vec<usize> {
        match self {
            TerminalLayout::Terminal(id) => vec![*id],
            TerminalLayout::Horizontal { splits, .. } | TerminalLayout::Vertical { splits, .. } => {
                splits.iter().flat_map(|s| s.collect_leaves()).collect()
            }
        }
    }

    /// Remove a terminal ID from the layout.
    /// Returns true if the layout root itself should be removed (i.e. it was that terminal).
    pub fn remove_id(&mut self, target_id: usize) -> bool {
        match self {
            TerminalLayout::Terminal(id) => *id == target_id,
            TerminalLayout::Horizontal { splits, weights }
            | TerminalLayout::Vertical { splits, weights } => {
                let mut found_idx = None;
                for (i, split) in splits.iter_mut().enumerate() {
                    if split.remove_id(target_id) {
                        found_idx = Some(i);
                        break;
                    }
                }

                if let Some(idx) = found_idx {
                    splits.remove(idx);
                    if !weights.is_empty() {
                        weights.remove(idx.min(weights.len() - 1));
                        // Normalize weights
                        let total: f32 = weights.iter().sum();
                        if total > 0.0 {
                            for w in weights.iter_mut() {
                                *w /= total;
                            }
                        }
                    }

                    if splits.is_empty() {
                        return true;
                    }

                    if splits.len() == 1 {
                        // Collapse: replace self with the only remaining child
                        *self = splits.remove(0);
                    }
                }
                false // Root is not the terminal
            }
        }
    }

    /// Create a grid layout.
    /// Returns (layout, next_id). If `rows == 0` or `cols == 0`, returns a
    /// single-pane fallback layout `(TerminalLayout::Terminal(start_id), start_id + 1)`.
    pub fn grid(rows: usize, cols: usize, start_id: usize) -> (Self, usize) {
        if rows < 1 || cols < 1 {
            return (TerminalLayout::Terminal(start_id), start_id + 1);
        }

        let mut next_id = start_id;
        let mut row_splits = Vec::new();

        for _ in 0..rows {
            let mut col_splits = Vec::new();
            for _ in 0..cols {
                col_splits.push(TerminalLayout::Terminal(next_id));
                next_id += 1;
            }

            if cols == 1 {
                row_splits.push(col_splits.remove(0));
            } else {
                row_splits.push(TerminalLayout::Horizontal {
                    splits: col_splits,
                    weights: vec![1.0 / cols as f32; cols],
                });
            }
        }

        if rows == 1 {
            (row_splits.remove(0), next_id)
        } else {
            (
                TerminalLayout::Vertical {
                    splits: row_splits,
                    weights: vec![1.0 / rows as f32; rows],
                },
                next_id,
            )
        }
    }

    /// Validate structural invariants of a `TerminalLayout` (used after deserialization).
    ///
    /// Enforces:
    /// - Nesting depth <= `MAX_LAYOUT_DEPTH` (8)
    /// - Total leaf count <= `MAX_LAYOUT_TERMINALS` (16)
    /// - Non-empty `splits` with `splits.len() == weights.len()`
    /// - All weights finite and strictly positive (`w.is_finite() && w > 0.0`)
    /// - No duplicate terminal leaf IDs
    pub fn validate(&self) -> Result<(), String> {
        let mut seen_ids = HashSet::new();
        self.validate_recursive(0, &mut seen_ids)
    }

    fn validate_recursive(
        &self,
        depth: usize,
        seen_ids: &mut HashSet<usize>,
    ) -> Result<(), String> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(format!(
                "Terminal layout exceeds maximum nesting depth of {}",
                MAX_LAYOUT_DEPTH
            ));
        }

        match self {
            TerminalLayout::Terminal(id) => {
                if !seen_ids.insert(*id) {
                    return Err(format!("Duplicate terminal leaf ID {} in layout", id));
                }
                if seen_ids.len() > MAX_LAYOUT_TERMINALS {
                    return Err(format!(
                        "Terminal layout exceeds maximum of {} terminals",
                        MAX_LAYOUT_TERMINALS
                    ));
                }
                Ok(())
            }
            TerminalLayout::Horizontal { splits, weights }
            | TerminalLayout::Vertical { splits, weights } => {
                if splits.is_empty() {
                    return Err("Terminal layout split node cannot have empty splits".to_string());
                }
                if splits.len() != weights.len() {
                    return Err(format!(
                        "Terminal layout split count ({}) does not match weights count ({})",
                        splits.len(),
                        weights.len()
                    ));
                }
                for (i, w) in weights.iter().enumerate() {
                    if !w.is_finite() || *w <= 0.0 {
                        return Err(format!(
                            "Terminal layout weight at index {} is invalid ({})",
                            i, w
                        ));
                    }
                }
                for child in splits {
                    child.validate_recursive(depth + 1, seen_ids)?;
                }
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_zero_dimensions_fallback_to_single_terminal() {
        let (layout, next_id) = TerminalLayout::grid(0, 0, 5);
        assert!(matches!(layout, TerminalLayout::Terminal(5)));
        assert_eq!(next_id, 6);

        let (layout_r0, next_r0) = TerminalLayout::grid(0, 3, 1);
        assert!(matches!(layout_r0, TerminalLayout::Terminal(1)));
        assert_eq!(next_r0, 2);

        let (layout_c0, next_c0) = TerminalLayout::grid(3, 0, 2);
        assert!(matches!(layout_c0, TerminalLayout::Terminal(2)));
        assert_eq!(next_c0, 3);
    }

    #[test]
    fn validate_accepts_valid_grid() {
        let (layout, _) = TerminalLayout::grid(2, 2, 1);
        assert!(layout.validate().is_ok());
    }

    #[test]
    fn validate_rejects_depth_over_limit() {
        let mut layout = TerminalLayout::Terminal(1);
        for i in 2..=11 {
            layout = TerminalLayout::Horizontal {
                splits: vec![layout, TerminalLayout::Terminal(i)],
                weights: vec![0.5, 0.5],
            };
        }
        assert!(layout.validate().is_err());
    }

    #[test]
    fn validate_rejects_mismatched_weights_and_empty_splits() {
        let empty = TerminalLayout::Horizontal {
            splits: vec![],
            weights: vec![],
        };
        assert!(empty.validate().is_err());

        let mismatch = TerminalLayout::Vertical {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![1.0],
        };
        assert!(mismatch.validate().is_err());
    }

    #[test]
    fn validate_rejects_nan_and_non_positive_weights() {
        let nan_w = TerminalLayout::Horizontal {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![f32::NAN, 0.5],
        };
        assert!(nan_w.validate().is_err());

        let zero_w = TerminalLayout::Horizontal {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![0.0, 1.0],
        };
        assert!(zero_w.validate().is_err());

        let neg_w = TerminalLayout::Horizontal {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![-0.5, 1.5],
        };
        assert!(neg_w.validate().is_err());
    }

    #[test]
    fn validate_rejects_too_many_terminals_and_duplicates() {
        let (too_many, _) = TerminalLayout::grid(10, 50, 1);
        assert!(too_many.validate().is_err());

        let dup = TerminalLayout::Horizontal {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(1)],
            weights: vec![0.5, 0.5],
        };
        assert!(dup.validate().is_err());
    }

    #[test]
    fn validate_enforces_exact_depth_and_terminal_boundaries() {
        // Depth 8 (root at 0 -> 8 levels of splits) should succeed
        let mut depth_8 = TerminalLayout::Terminal(1);
        for i in 2..=9 {
            depth_8 = TerminalLayout::Horizontal {
                splits: vec![depth_8, TerminalLayout::Terminal(i)],
                weights: vec![0.5, 0.5],
            };
        }
        assert!(depth_8.validate().is_ok());

        // Depth 9 should be rejected
        let depth_9 = TerminalLayout::Vertical {
            splits: vec![depth_8, TerminalLayout::Terminal(10)],
            weights: vec![0.5, 0.5],
        };
        assert!(depth_9.validate().is_err());

        // Exactly 16 terminals (4x4 grid) should succeed
        let (grid_16, _) = TerminalLayout::grid(4, 4, 1);
        assert!(grid_16.validate().is_ok());

        // 17 terminals should be rejected
        let (grid_16_a, next_id) = TerminalLayout::grid(4, 4, 1);
        let over_16 = TerminalLayout::Horizontal {
            splits: vec![grid_16_a, TerminalLayout::Terminal(next_id)],
            weights: vec![0.9, 0.1],
        };
        assert!(over_16.validate().is_err());
    }

    #[test]
    fn validate_rejects_infinite_weights() {
        let inf_w = TerminalLayout::Horizontal {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![f32::INFINITY, 0.5],
        };
        assert!(inf_w.validate().is_err());

        let neg_inf_w = TerminalLayout::Vertical {
            splits: vec![TerminalLayout::Terminal(1), TerminalLayout::Terminal(2)],
            weights: vec![f32::NEG_INFINITY, 0.5],
        };
        assert!(neg_inf_w.validate().is_err());
    }
}
