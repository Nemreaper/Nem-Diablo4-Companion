//! Skill Tree snapshot solver, world-space hit-testing, rotated `21x21` Paragon
//! board world layout, facing-gate connector derivation, Glyph radius coverage,
//! and deterministic BFS single-`NEXT` selectors.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use thiserror::Error;

use crate::catalog::{CatalogSkillTree, CompiledD4Catalog};
use crate::maxroll::slice_flat_leveling_allocations;
use crate::model::{
    ParagonBoardConnector, ParagonStep, ParagonWorldLayout, PlacedParagonBoard, SkillTreeStep,
};

pub use crate::maxroll::LEVELING_SLICE_BUDGETS;

/// Width and height of every Diablo IV Paragon board grid (`0..21`).
pub const PARAGON_BOARD_SIZE: u8 = 21;

/// World-space size of a single Paragon cell in abstract canvas units.
pub const PARAGON_CELL_STEP: f32 = 24.0;

/// World-space separation gap between adjacent `21x21` Paragon boards.
pub const PARAGON_BOARD_GAP: f32 = 48.0;

/// Maximum absolute grid coordinate permitted for imported Paragon board placements (`ST1`).
pub const MAX_PARAGON_WORLD_COORD: i32 = 100_000;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum GeometryError {
    #[error("Paragon cell ({row}, {col}) is out of 21x21 bounds (0..21)")]
    CellOutOfBounds { row: u8, col: u8 },
    #[error("invalid Paragon rotation {rotation_deg} degrees (must be 0, 90, 180, or 270)")]
    InvalidRotation { rotation_deg: u16 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextSkillTarget {
    pub node_id: String,
    pub point_index: usize,
    pub current_rank: u8,
    pub target_rank: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NextParagonTarget {
    pub board_id: String,
    pub step_index: usize,
    pub row: u8,
    pub col: u8,
}

/// Deterministically slices a flat 70–83-point leveling allocation sequence into
/// 5 full-snapshot prefix [`SkillTreeStep`] values (`15 / 30 / 45 / 60 / 70`, `ADR-0007`).
pub fn slice_flat_leveling_tree(
    flat_allocations: &[String],
    _tree: &CatalogSkillTree,
) -> Vec<SkillTreeStep> {
    slice_flat_leveling_allocations(flat_allocations)
}

/// Scans `step.allocations` from Point 1 up to `point_budget` and returns at most ONE
/// unsatisfied Skill Tree target (`allocated[node] < required_rank_at_index`, `B3`).
pub fn resolve_next_skill_node(
    step: &SkillTreeStep,
    point_budget: u8,
    allocated: &BTreeMap<String, u8>,
) -> Option<NextSkillTarget> {
    let mut seen_ranks: BTreeMap<&str, u8> = BTreeMap::new();
    for (point_index, node_id) in step
        .allocations
        .iter()
        .take(usize::from(point_budget))
        .enumerate()
    {
        let required_rank = {
            let entry = seen_ranks.entry(node_id.as_str()).or_insert(0);
            *entry = entry.saturating_add(1);
            *entry
        };
        let current_rank = allocated.get(node_id).copied().unwrap_or(0);
        if current_rank < required_rank {
            return Some(NextSkillTarget {
                node_id: node_id.clone(),
                point_index,
                current_rank,
                target_rank: required_rank,
            });
        }
    }
    None
}

/// Counts extra ranks present in `allocated` above `step.target_ranks` after respecs (`B3`).
pub fn count_skill_refund_ranks(step: &SkillTreeStep, allocated: &BTreeMap<String, u8>) -> usize {
    allocated
        .iter()
        .map(|(node_id, &alloc_rank)| {
            let target = step.target_ranks.get(node_id).copied().unwrap_or(0);
            usize::from(alloc_rank.saturating_sub(target))
        })
        .sum()
}

/// Exact `21x21` clockwise Paragon grid rotation (`0`, `90`, `180`, `270` degrees).
/// Validates `row < 21`, `col < 21`, and `rotation_deg` in `{0, 90, 180, 270}` (`B8`).
pub fn rotate_paragon_cell(row: u8, col: u8, rotation_deg: u16) -> Result<(u8, u8), GeometryError> {
    if row >= PARAGON_BOARD_SIZE || col >= PARAGON_BOARD_SIZE {
        return Err(GeometryError::CellOutOfBounds { row, col });
    }
    let last = PARAGON_BOARD_SIZE - 1;
    match rotation_deg {
        0 => Ok((row, col)),
        90 => Ok((col, last - row)),
        180 => Ok((last - row, last - col)),
        270 => Ok((last - col, row)),
        _ => Err(GeometryError::InvalidRotation { rotation_deg }),
    }
}

/// Inverse `21x21` rotation mapping a rotated display cell back to its unrotated coordinate.
pub fn inverse_rotate_paragon_cell(
    rot_row: u8,
    rot_col: u8,
    rotation_deg: u16,
) -> Result<(u8, u8), GeometryError> {
    if rot_row >= PARAGON_BOARD_SIZE || rot_col >= PARAGON_BOARD_SIZE {
        return Err(GeometryError::CellOutOfBounds {
            row: rot_row,
            col: rot_col,
        });
    }
    let inv_deg = match rotation_deg {
        0 => 0,
        90 => 270,
        180 => 180,
        270 => 90,
        _ => return Err(GeometryError::InvalidRotation { rotation_deg }),
    };
    rotate_paragon_cell(rot_row, rot_col, inv_deg)
}

/// Returns the world-space center `(x, y)` of an unrotated `(row, col)` cell on a placed board.
pub fn paragon_cell_world_center(
    board: &PlacedParagonBoard,
    unrotated_row: u8,
    unrotated_col: u8,
) -> Result<(f32, f32), GeometryError> {
    let (rot_row, rot_col) = rotate_paragon_cell(unrotated_row, unrotated_col, board.rotation_deg)?;
    let (min_x, min_y, _, _) = board.bounds;
    let x = min_x + (f32::from(rot_col) + 0.5) * PARAGON_CELL_STEP;
    let y = min_y + (f32::from(rot_row) + 0.5) * PARAGON_CELL_STEP;
    Ok((x, y))
}

fn find_catalog_start_cell(board_id: &str, catalog: &CompiledD4Catalog) -> Option<(u8, u8)> {
    let board = catalog.paragon_board(board_id)?;
    let width = usize::from(board.width.max(1));
    let mut best: Option<(u8, u8)> = None;
    for (&idx, node_id) in &board.cells {
        if catalog.paragon_node(node_id).is_some_and(|n| n.is_start) {
            let r = u8::try_from(usize::from(idx) / width).ok()?;
            let c = u8::try_from(usize::from(idx) % width).ok()?;
            if best.is_none_or(|prev| (r, c) < prev) {
                best = Some((r, c));
            }
        }
    }
    best
}

fn is_valid_gate_cell(
    board_id: &str,
    unrot_row: u8,
    unrot_col: u8,
    catalog: &CompiledD4Catalog,
) -> bool {
    if let Some(board) = catalog.paragon_board(board_id) {
        board
            .node_at(unrot_row, unrot_col)
            .and_then(|nid| catalog.paragon_node(nid))
            .is_some_and(|n| n.is_gate)
    } else {
        matches!(
            (unrot_row, unrot_col),
            (0, 10) | (10, 0) | (10, 20) | (20, 10)
        )
    }
}

fn claim_non_overlapping_grid_slot(
    desired_x: i32,
    desired_y: i32,
    occupied: &mut BTreeSet<(i32, i32)>,
) -> (i32, i32) {
    if occupied.insert((desired_x, desired_y)) {
        return (desired_x, desired_y);
    }
    for radius in 1i32..=64 {
        for dy in -radius..=radius {
            for dx in -radius..=radius {
                if dx.abs().max(dy.abs()) != radius {
                    continue;
                }
                let candidate = (desired_x.saturating_add(dx), desired_y.saturating_add(dy));
                if occupied.insert(candidate) {
                    return candidate;
                }
            }
        }
    }
    (desired_x, desired_y)
}

/// Stitches up to 5 rotated `21x21` Paragon boards into pairwise-disjoint world-space bounds,
/// populates `start_board_id` / `start_cell` / `world_bounds` (`None` when `step.boards.is_empty()`),
/// and derives facing-gate [`ParagonBoardConnector`] edges (`B13`, `B15`).
pub fn compute_paragon_world_layout(
    step: &ParagonStep,
    catalog: &CompiledD4Catalog,
) -> ParagonWorldLayout {
    if step.boards.is_empty() {
        return ParagonWorldLayout::default();
    }

    let board_span = f32::from(PARAGON_BOARD_SIZE) * PARAGON_CELL_STEP;
    let pitch = board_span + PARAGON_BOARD_GAP;

    let mut occupied: BTreeSet<(i32, i32)> = BTreeSet::new();
    let mut placed_boards = Vec::with_capacity(step.boards.len());
    let mut world_bounds: Option<(f32, f32, f32, f32)> = None;

    for (step_index, b) in step.boards.iter().enumerate() {
        let (wx, wy) = claim_non_overlapping_grid_slot(b.world_x, b.world_y, &mut occupied);
        let min_x = (wx as f32) * pitch;
        let min_y = (wy as f32) * pitch;
        let max_x = min_x + board_span;
        let max_y = min_y + board_span;

        world_bounds = Some(match world_bounds {
            None => (min_x, min_y, max_x, max_y),
            Some((ax0, ay0, ax1, ay1)) => (
                ax0.min(min_x),
                ay0.min(min_y),
                ax1.max(max_x),
                ay1.max(max_y),
            ),
        });

        placed_boards.push(PlacedParagonBoard {
            board_id: b.board_id.clone(),
            step_index,
            rotation_deg: b.rotation_deg,
            world_x: wx,
            world_y: wy,
            bounds: (min_x, min_y, max_x, max_y),
            glyph_id: b.glyph_id.clone(),
            glyph_radius: b.glyph_radius,
        });
    }

    // Resolve B0 Start board and unrotated Start cell.
    let mut start_board_id: Option<String> = None;
    let mut start_cell: Option<(u8, u8)> = None;
    for b in &step.boards {
        if let Some(cell) = find_catalog_start_cell(&b.board_id, catalog) {
            start_board_id = Some(b.board_id.clone());
            start_cell = Some(cell);
            break;
        }
    }
    if start_board_id.is_none()
        && let Some(first) = step.boards.first()
    {
        start_board_id = Some(first.board_id.clone());
        start_cell = first.unrotated_cells.iter().next().copied();
    }

    // Derive facing-gate connectors for every pair of grid-adjacent boards whose
    // facing rotated gate cells are both allocated.
    let mut connectors = Vec::new();
    for i in 0..step.boards.len() {
        for j in (i + 1)..step.boards.len() {
            let dx = i64::from(placed_boards[j].world_x) - i64::from(placed_boards[i].world_x);
            let dy = i64::from(placed_boards[j].world_y) - i64::from(placed_boards[i].world_y);
            let Some((i_rot_gate, j_rot_gate)) = (match (dx, dy) {
                (0, -1) => Some(((0u8, 10u8), (20u8, 10u8))),
                (0, 1) => Some(((20u8, 10u8), (0u8, 10u8))),
                (-1, 0) => Some(((10u8, 0u8), (10u8, 20u8))),
                (1, 0) => Some(((10u8, 20u8), (10u8, 0u8))),
                _ => None,
            }) else {
                continue;
            };

            let Ok(i_unrot) = inverse_rotate_paragon_cell(
                i_rot_gate.0,
                i_rot_gate.1,
                step.boards[i].rotation_deg,
            ) else {
                continue;
            };
            let Ok(j_unrot) = inverse_rotate_paragon_cell(
                j_rot_gate.0,
                j_rot_gate.1,
                step.boards[j].rotation_deg,
            ) else {
                continue;
            };

            let bi = &step.boards[i];
            let bj = &step.boards[j];
            if bi.unrotated_cells.contains(&i_unrot)
                && bj.unrotated_cells.contains(&j_unrot)
                && is_valid_gate_cell(&bi.board_id, i_unrot.0, i_unrot.1, catalog)
                && is_valid_gate_cell(&bj.board_id, j_unrot.0, j_unrot.1, catalog)
            {
                connectors.push(ParagonBoardConnector {
                    from_board: bi.board_id.clone(),
                    from_cell: i_unrot,
                    to_board: bj.board_id.clone(),
                    to_cell: j_unrot,
                });
            }
        }
    }

    ParagonWorldLayout {
        boards: placed_boards,
        connectors,
        start_board_id,
        start_cell,
        world_bounds,
    }
}

/// World-space vector hit-testing for Skill Tree nodes (returns stringified node ID).
pub fn hit_test_skill_node(
    tree: &CatalogSkillTree,
    world_pos: (f32, f32),
    radius: f32,
) -> Option<String> {
    if !world_pos.0.is_finite() || !world_pos.1.is_finite() || !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let radius_sq = radius * radius;
    let mut best: Option<(f32, u32)> = None;
    for node in &tree.nodes {
        let dx = node.x - world_pos.0;
        let dy = node.y - world_pos.1;
        let dist_sq = dx * dx + dy * dy;
        if dist_sq <= radius_sq {
            let better = match best {
                None => true,
                Some((best_sq, best_id)) => {
                    dist_sq < best_sq
                        || ((dist_sq - best_sq).abs() <= f32::EPSILON && node.id < best_id)
                }
            };
            if better {
                best = Some((dist_sq, node.id));
            }
        }
    }
    best.map(|(_, id)| id.to_string())
}

/// World-space hit-testing for stitched Paragon boards, returning unrotated `(board_id, row, col)`.
pub fn hit_test_paragon_cell(
    layout: &ParagonWorldLayout,
    world_pos: (f32, f32),
) -> Option<(String, u8, u8)> {
    if layout.boards.is_empty() || !world_pos.0.is_finite() || !world_pos.1.is_finite() {
        return None;
    }
    for board in &layout.boards {
        let (min_x, min_y, max_x, max_y) = board.bounds;
        if world_pos.0 >= min_x
            && world_pos.0 < max_x
            && world_pos.1 >= min_y
            && world_pos.1 < max_y
        {
            let rot_col_f = ((world_pos.0 - min_x) / PARAGON_CELL_STEP).floor();
            let rot_row_f = ((world_pos.1 - min_y) / PARAGON_CELL_STEP).floor();
            if rot_col_f < 0.0 || rot_row_f < 0.0 {
                continue;
            }
            let rot_col = rot_col_f as u8;
            let rot_row = rot_row_f as u8;
            if rot_col >= PARAGON_BOARD_SIZE || rot_row >= PARAGON_BOARD_SIZE {
                continue;
            }
            let (unrot_row, unrot_col) =
                inverse_rotate_paragon_cell(rot_row, rot_col, board.rotation_deg).ok()?;
            return Some((board.board_id.clone(), unrot_row, unrot_col));
        }
    }
    None
}

/// Computes exact set of `(row, col)` cells covered by a Glyph Manhattan diamond radius
/// (`<= radius`, supporting base radius `3`, Lv 15 radius `4`, Lv 46+ radius `5`).
pub fn glyph_radius_cells(socket_row: u8, socket_col: u8, radius: u8) -> BTreeSet<(u8, u8)> {
    let mut cells = BTreeSet::new();
    if socket_row >= PARAGON_BOARD_SIZE || socket_col >= PARAGON_BOARD_SIZE {
        return cells;
    }
    for r in 0..PARAGON_BOARD_SIZE {
        for c in 0..PARAGON_BOARD_SIZE {
            if r.abs_diff(socket_row) + c.abs_diff(socket_col) <= radius {
                cells.insert((r, c));
            }
        }
    }
    cells
}

/// Deterministic BFS-connected single-`NEXT` Paragon node selector (`B3`, `B15`, `N17`).
pub fn resolve_next_paragon_target(
    step: &ParagonStep,
    layout: &ParagonWorldLayout,
    allocated: &BTreeSet<(String, u8, u8)>,
) -> Option<NextParagonTarget> {
    if step.boards.is_empty() {
        return None;
    }
    let start_id = layout.start_board_id.as_deref()?;

    let mut board_by_id: BTreeMap<&str, (usize, &crate::model::ParagonBoardPlacement)> =
        BTreeMap::new();
    for (step_idx, board) in step.boards.iter().enumerate() {
        board_by_id
            .entry(board.board_id.as_str())
            .or_insert((step_idx, board));
    }
    if !board_by_id.contains_key(start_id) {
        return None;
    }

    // 1–2) Traverse connected boards from B0 using deterministic `(step_index, board_id)` tie-break.
    let mut visited_boards: BTreeSet<&str> = BTreeSet::new();
    let mut board_queue: VecDeque<(&str, Option<(u8, u8)>)> = VecDeque::new();
    let mut ordered_boards: Vec<(&str, Option<(u8, u8)>)> = Vec::new();

    visited_boards.insert(start_id);
    board_queue.push_back((start_id, layout.start_cell));

    while let Some((curr_id, entry_cell)) = board_queue.pop_front() {
        ordered_boards.push((curr_id, entry_cell));

        let mut neighbors: Vec<(usize, &str, (u8, u8))> = Vec::new();
        for conn in &layout.connectors {
            let candidate = if conn.from_board == curr_id {
                Some((conn.to_board.as_str(), conn.to_cell))
            } else if conn.to_board == curr_id {
                Some((conn.from_board.as_str(), conn.from_cell))
            } else {
                None
            };
            if let Some((nbr_id, nbr_entry)) = candidate
                && !visited_boards.contains(nbr_id)
                && let Some(&(nbr_step_idx, _)) = board_by_id.get(nbr_id)
            {
                neighbors.push((nbr_step_idx, nbr_id, nbr_entry));
            }
        }
        neighbors.sort_by(|a, b| {
            a.0.cmp(&b.0)
                .then_with(|| a.1.cmp(b.1))
                .then_with(|| a.2.cmp(&b.2))
        });

        for (_, nbr_id, nbr_entry) in neighbors {
            if visited_boards.insert(nbr_id) {
                board_queue.push_back((nbr_id, Some(nbr_entry)));
            }
        }
    }

    // Append any disconnected boards in ascending `(step_index, board_id)` order.
    let mut disconnected: Vec<(usize, &str)> = step
        .boards
        .iter()
        .enumerate()
        .filter(|(_, b)| !visited_boards.contains(b.board_id.as_str()))
        .map(|(idx, b)| (idx, b.board_id.as_str()))
        .collect();
    disconnected.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(b.1)));
    for (_, disc_id) in disconnected {
        if visited_boards.insert(disc_id) {
            ordered_boards.push((disc_id, None));
        }
    }

    // 3) Within each board, run 4-neighbor orthogonal BFS from its entry cell (`(row, col)` tie-break),
    //    then scan any remaining disconnected target cells in ascending `(row, col)` order.
    for (board_id, entry_opt) in ordered_boards {
        let Some(&(step_index, board)) = board_by_id.get(board_id) else {
            continue;
        };
        if board.unrotated_cells.is_empty() {
            continue;
        }

        let entry = entry_opt.or_else(|| board.unrotated_cells.iter().next().copied());
        let mut visited_cells: BTreeSet<(u8, u8)> = BTreeSet::new();
        let mut cell_queue: VecDeque<(u8, u8)> = VecDeque::new();

        if let Some(start) = entry {
            visited_cells.insert(start);
            cell_queue.push_back(start);
        }

        while let Some((r, c)) = cell_queue.pop_front() {
            if board.unrotated_cells.contains(&(r, c))
                && !allocated.contains(&(board.board_id.clone(), r, c))
            {
                return Some(NextParagonTarget {
                    board_id: board.board_id.clone(),
                    step_index,
                    row: r,
                    col: c,
                });
            }

            // 4 orthogonal neighbors in strictly ascending `(row, col)` order.
            let candidates = [
                r.checked_sub(1).map(|nr| (nr, c)),
                c.checked_sub(1).map(|nc| (r, nc)),
                (c + 1 < PARAGON_BOARD_SIZE).then_some((r, c + 1)),
                (r + 1 < PARAGON_BOARD_SIZE).then_some((r + 1, c)),
            ];
            for (nr, nc) in candidates.into_iter().flatten() {
                if board.unrotated_cells.contains(&(nr, nc)) && visited_cells.insert((nr, nc)) {
                    cell_queue.push_back((nr, nc));
                }
            }
        }

        // Remaining disconnected cells on this board in ascending `(row, col)` order.
        for &(r, c) in &board.unrotated_cells {
            if !allocated.contains(&(board.board_id.clone(), r, c)) {
                return Some(NextParagonTarget {
                    board_id: board.board_id.clone(),
                    step_index,
                    row: r,
                    col: c,
                });
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::load_embedded_catalog;
    use crate::model::{ClassId, ParagonBoardPlacement};
    use crate::starters::starter_preset_by_id;

    #[test]
    fn skill_tree_snapshot_next_respects_point_budget_and_counts_respec_refunds() {
        let mut target_ranks = BTreeMap::new();
        target_ranks.insert("100".into(), 2);
        target_ranks.insert("200".into(), 1);
        target_ranks.insert("300".into(), 1);

        let step = SkillTreeStep {
            id: "lv_1_15".into(),
            display_name: "Lv 1–15".into(),
            allocations: vec!["100".into(), "200".into(), "100".into(), "300".into()],
            target_ranks,
        };

        let mut allocated = BTreeMap::new();
        assert_eq!(
            resolve_next_skill_node(&step, 3, &allocated),
            Some(NextSkillTarget {
                node_id: "100".into(),
                point_index: 0,
                current_rank: 0,
                target_rank: 1,
            })
        );

        allocated.insert("100".into(), 1);
        allocated.insert("200".into(), 1);
        assert_eq!(
            resolve_next_skill_node(&step, 3, &allocated),
            Some(NextSkillTarget {
                node_id: "100".into(),
                point_index: 2,
                current_rank: 1,
                target_rank: 2,
            })
        );

        // Satisfying first 3 points hits budget 3 -> None (even though 4th entry "300" is unallocated).
        allocated.insert("100".into(), 2);
        assert_eq!(resolve_next_skill_node(&step, 3, &allocated), None);
        assert_eq!(
            resolve_next_skill_node(&step, 4, &allocated),
            Some(NextSkillTarget {
                node_id: "300".into(),
                point_index: 3,
                current_rank: 0,
                target_rank: 1,
            })
        );

        // Respec refund count: extra ranks above target_ranks plus ranks on removed skills.
        allocated.insert("100".into(), 4); // +2 over target 2
        allocated.insert("999".into(), 3); // +3 not in target
        assert_eq!(count_skill_refund_ranks(&step, &allocated), 5);
    }

    #[test]
    fn rotate_paragon_cell_validates_bounds_direction_and_four_rotations_identity() {
        assert_eq!(rotate_paragon_cell(0, 0, 90), Ok((0, 20)));
        assert_eq!(rotate_paragon_cell(0, 20, 90), Ok((20, 20)));
        assert_eq!(rotate_paragon_cell(20, 20, 90), Ok((20, 0)));
        assert_eq!(rotate_paragon_cell(20, 0, 90), Ok((0, 0)));

        // Every cell across 21x21 satisfies 4x90° identity and inverse round-trip.
        for r in 0..PARAGON_BOARD_SIZE {
            for c in 0..PARAGON_BOARD_SIZE {
                let (r1, c1) = rotate_paragon_cell(r, c, 90).expect("rot 90");
                let (r2, c2) = rotate_paragon_cell(r1, c1, 90).expect("rot 180");
                let (r3, c3) = rotate_paragon_cell(r2, c2, 90).expect("rot 270");
                let (r4, c4) = rotate_paragon_cell(r3, c3, 90).expect("rot 360");
                assert_eq!((r4, c4), (r, c));
                assert_eq!(rotate_paragon_cell(r, c, 180), Ok((r2, c2)));
                assert_eq!(rotate_paragon_cell(r, c, 270), Ok((r3, c3)));
                for deg in [0, 90, 180, 270] {
                    let (rr, cc) = rotate_paragon_cell(r, c, deg).expect("rot");
                    assert_eq!(inverse_rotate_paragon_cell(rr, cc, deg), Ok((r, c)));
                }
            }
        }

        // Negative bounds & rotation validation.
        assert_eq!(
            rotate_paragon_cell(21, 0, 0),
            Err(GeometryError::CellOutOfBounds { row: 21, col: 0 })
        );
        assert_eq!(
            rotate_paragon_cell(0, 21, 90),
            Err(GeometryError::CellOutOfBounds { row: 0, col: 21 })
        );
        assert_eq!(
            rotate_paragon_cell(5, 5, 45),
            Err(GeometryError::InvalidRotation { rotation_deg: 45 })
        );
        assert_eq!(
            rotate_paragon_cell(5, 5, 360),
            Err(GeometryError::InvalidRotation { rotation_deg: 360 })
        );
    }

    #[test]
    fn live_paladin_wb6xyg0u_layout_disjoint_bounds_exact_branching_connectors_and_bfs_order() {
        let catalog = load_embedded_catalog();
        let paladin =
            starter_preset_by_id("starter_paladin_blessed_hammer").expect("Paladin starter");
        let endgame_starter = paladin
            .profiles
            .iter()
            .find(|p| p.id == "endgame_starter")
            .expect("Endgame Starter profile");
        let step = endgame_starter
            .paragon_steps
            .last()
            .expect("Endgame Starter paragon step");
        assert_eq!(step.boards.len(), 5);

        let layout = compute_paragon_world_layout(step, catalog);
        assert_eq!(layout.boards.len(), 5);
        assert_eq!(layout.start_board_id.as_deref(), Some("Paragon_Paladin_00"));
        assert_eq!(layout.start_cell, Some((14, 10)));
        assert!(layout.world_bounds.is_some());

        // Pairwise disjoint bounding boxes across all 5 boards.
        for i in 0..layout.boards.len() {
            let (ax0, ay0, ax1, ay1) = layout.boards[i].bounds;
            assert!(ax1 > ax0 && ay1 > ay0);
            for j in (i + 1)..layout.boards.len() {
                let (bx0, by0, bx1, by1) = layout.boards[j].bounds;
                let separated = ax1 <= bx0 || bx1 <= ax0 || ay1 <= by0 || by1 <= ay0;
                assert!(
                    separated,
                    "boards {} and {} overlap: {:?} vs {:?}",
                    layout.boards[i].board_id,
                    layout.boards[j].board_id,
                    layout.boards[i].bounds,
                    layout.boards[j].bounds
                );
            }
        }

        // Exact 4 branching connectors: 1-2, 2-3, 2-4, 2-5 with zero false 3-4 / 4-5 bridge.
        assert_eq!(layout.connectors.len(), 4);
        let edges: BTreeSet<(&str, &str)> = layout
            .connectors
            .iter()
            .map(|c| (c.from_board.as_str(), c.to_board.as_str()))
            .collect();
        assert!(edges.contains(&("Paragon_Paladin_00", "Paragon_Paladin_02")));
        assert!(edges.contains(&("Paragon_Paladin_02", "Paragon_Paladin_06")));
        assert!(edges.contains(&("Paragon_Paladin_02", "Paragon_Paladin_01")));
        assert!(edges.contains(&("Paragon_Paladin_02", "Paragon_Paladin_09")));
        assert!(!edges.contains(&("Paragon_Paladin_06", "Paragon_Paladin_01")));
        assert!(!edges.contains(&("Paragon_Paladin_01", "Paragon_Paladin_09")));

        // Verify world hit-testing returns exact unrotated coordinates on rotated boards (270° and 180°).
        for placed in &layout.boards {
            let sample_cell = (0u8, 10u8);
            let center =
                paragon_cell_world_center(placed, sample_cell.0, sample_cell.1).expect("center");
            assert_eq!(
                hit_test_paragon_cell(&layout, center),
                Some((placed.board_id.clone(), sample_cell.0, sample_cell.1))
            );
        }

        // Verify BFS order: B1 -> B2 -> B3 (Paladin_06) -> B4 (Paladin_01) -> B5 (Paladin_09) -> None.
        let mut allocated: BTreeSet<(String, u8, u8)> = BTreeSet::new();
        let first = resolve_next_paragon_target(step, &layout, &allocated).expect("first target");
        assert_eq!(first.board_id, "Paragon_Paladin_00");
        assert_eq!((first.row, first.col), (13, 10));

        // Fill B1 (step_index 0) and B2 (step_index 1) -> next MUST be B3 (Paragon_Paladin_06, step_index 2)
        // NOT B4 (Paragon_Paladin_01, lexicographically earlier ID but step_index 3).
        for b in &step.boards[0..2] {
            for &(r, c) in &b.unrotated_cells {
                allocated.insert((b.board_id.clone(), r, c));
            }
        }
        let b3_next = resolve_next_paragon_target(step, &layout, &allocated).expect("B3 target");
        assert_eq!(b3_next.board_id, "Paragon_Paladin_06");
        assert_eq!(b3_next.step_index, 2);

        // Fill B3 -> next MUST be B4 (Paragon_Paladin_01, step_index 3) at its unrotated entry gate (0, 10).
        for &(r, c) in &step.boards[2].unrotated_cells {
            allocated.insert((step.boards[2].board_id.clone(), r, c));
        }
        let b4_next = resolve_next_paragon_target(step, &layout, &allocated).expect("B4 target");
        assert_eq!(b4_next.board_id, "Paragon_Paladin_01");
        assert_eq!(b4_next.step_index, 3);
        assert_eq!((b4_next.row, b4_next.col), (0, 10));

        // Fill B4 -> next MUST be B5 (Paragon_Paladin_09, step_index 4) at its unrotated entry gate (0, 10).
        for &(r, c) in &step.boards[3].unrotated_cells {
            allocated.insert((step.boards[3].board_id.clone(), r, c));
        }
        let b5_next = resolve_next_paragon_target(step, &layout, &allocated).expect("B5 target");
        assert_eq!(b5_next.board_id, "Paragon_Paladin_09");
        assert_eq!(b5_next.step_index, 4);
        assert_eq!((b5_next.row, b5_next.col), (0, 10));

        // Fill B5 -> None.
        for &(r, c) in &step.boards[4].unrotated_cells {
            allocated.insert((step.boards[4].board_id.clone(), r, c));
        }
        assert_eq!(resolve_next_paragon_target(step, &layout, &allocated), None);
    }

    #[test]
    fn rogue_grid_adjacent_non_facing_boards_produce_no_false_connector() {
        let catalog = load_embedded_catalog();
        let rogue = starter_preset_by_id("starter_rogue_barrage").expect("Rogue starter");
        let starter = rogue
            .profiles
            .iter()
            .find(|p| p.id == "endgame_starter")
            .expect("Endgame Starter");
        let step = starter.paragon_steps.last().expect("paragon step");
        let layout = compute_paragon_world_layout(step, catalog);

        // Rogue B1 (0,0) and B5 (1,0) are grid-adjacent but have NO facing gates -> exactly 4 connectors.
        assert_eq!(layout.connectors.len(), 4);
        assert!(
            !layout.connectors.iter().any(|c| {
                (c.from_board == "Paragon_Rogue_00" && c.to_board == "Paragon_Rogue_08")
                    || (c.from_board == "Paragon_Rogue_08" && c.to_board == "Paragon_Rogue_00")
            }),
            "grid-adjacent boards without allocated facing gates must not connect"
        );
    }

    #[test]
    fn zero_board_paragon_step_b15_returns_none_with_zero_panics() {
        let catalog = load_embedded_catalog();
        let empty_step = ParagonStep {
            id: "empty".into(),
            display_name: "Empty Paragon".into(),
            boards: Vec::new(),
        };

        let layout = compute_paragon_world_layout(&empty_step, catalog);
        assert!(layout.boards.is_empty());
        assert!(layout.connectors.is_empty());
        assert_eq!(layout.start_board_id, None);
        assert_eq!(layout.start_cell, None);
        assert_eq!(layout.world_bounds, None);

        let allocated = BTreeSet::new();
        assert_eq!(
            resolve_next_paragon_target(&empty_step, &layout, &allocated),
            None
        );
        assert_eq!(hit_test_paragon_cell(&layout, (0.0, 0.0)), None);
    }

    #[test]
    fn glyph_radius_cells_covers_manhattan_radii_three_four_and_five() {
        let r3 = glyph_radius_cells(10, 10, 3);
        let r4 = glyph_radius_cells(10, 10, 4);
        let r5 = glyph_radius_cells(10, 10, 5);

        assert_eq!(r3.len(), 25);
        assert_eq!(r4.len(), 41);
        assert_eq!(r5.len(), 61);
        assert!(r3.contains(&(10, 10)));
        assert!(r3.contains(&(7, 10)));
        assert!(!r3.contains(&(6, 10)));
        assert!(r4.contains(&(6, 10)));
        assert!(!r4.contains(&(5, 10)));
        assert!(r5.contains(&(5, 10)));

        // Corner clipping stays inside 0..21.
        let corner = glyph_radius_cells(0, 0, 3);
        assert_eq!(corner.len(), 10);
        assert!(corner.iter().all(|&(r, c)| r < 21 && c < 21));
        assert!(glyph_radius_cells(21, 0, 3).is_empty());
    }

    #[test]
    fn hit_test_skill_node_and_slice_flat_leveling_tree_work_on_real_paladin_tree() {
        let catalog = load_embedded_catalog();
        let pal_tree = catalog
            .class_skill_tree(ClassId::Paladin)
            .expect("Paladin tree");
        let target_node = &pal_tree.nodes[0];

        assert_eq!(
            hit_test_skill_node(pal_tree, (target_node.x, target_node.y), 30.0),
            Some(target_node.id.to_string())
        );
        assert_eq!(
            hit_test_skill_node(pal_tree, (target_node.x + 10.0, target_node.y), 30.0),
            Some(target_node.id.to_string())
        );
        assert_eq!(
            hit_test_skill_node(pal_tree, (999_999.0, 999_999.0), 30.0),
            None
        );
        assert_eq!(
            hit_test_skill_node(pal_tree, (target_node.x, target_node.y), -1.0),
            None
        );

        let flat: Vec<String> = (1..=83).map(|i| format!("node_{i}")).collect();
        let slices = slice_flat_leveling_tree(&flat, pal_tree);
        assert_eq!(slices.len(), 5);
        assert_eq!(slices[0].allocations.len(), 15);
        assert_eq!(slices[1].allocations.len(), 30);
        assert_eq!(slices[2].allocations.len(), 45);
        assert_eq!(slices[3].allocations.len(), 60);
        assert_eq!(slices[4].allocations.len(), 70);

        // Synthetic board fallback when board ID is not in catalog still guarantees disjoint bounds & valid start_cell.
        let synthetic_step = ParagonStep {
            id: "synth".into(),
            display_name: "Synthetic".into(),
            boards: vec![
                ParagonBoardPlacement {
                    board_id: "Custom_A".into(),
                    rotation_deg: 0,
                    world_x: 0,
                    world_y: 0,
                    unrotated_cells: BTreeSet::from([(5, 5), (5, 6)]),
                    ..ParagonBoardPlacement::default()
                },
                ParagonBoardPlacement {
                    board_id: "Custom_B".into(),
                    rotation_deg: 0,
                    world_x: 0,
                    world_y: 0, // intentionally colliding world_x/world_y!
                    unrotated_cells: BTreeSet::from([(1, 1)]),
                    ..ParagonBoardPlacement::default()
                },
            ],
        };
        let synth_layout = compute_paragon_world_layout(&synthetic_step, catalog);
        assert_eq!(synth_layout.start_board_id.as_deref(), Some("Custom_A"));
        assert_eq!(synth_layout.start_cell, Some((5, 5)));
        let (ax0, ay0, ax1, ay1) = synth_layout.boards[0].bounds;
        let (bx0, by0, bx1, by1) = synth_layout.boards[1].bounds;
        assert!(ax1 <= bx0 || bx1 <= ax0 || ay1 <= by0 || by1 <= ay0);
    }
}
