//! Finds assignments that keep mirrored performers mirrored after the move.

use crate::{
    assignment::{CollisionRisk, CompassRoute, IMPROVEMENT_PASSES, Moves, compare_scores},
    model::{Point, SymmetryAxis, SymmetryMode},
};
use std::collections::BTreeSet;

/// Performers closer to the axis than this belong to the center, in steps.
const AXIS_TOLERANCE: f32 = 0.25;

struct SymmetryConstraint {
    /// Source indices of performers who mirror each other.
    pairs: Vec<(usize, usize)>,
    /// Source indices of performers who stay on the axis.
    centers: Vec<usize>,
    tolerance: f32,
}

#[derive(Clone, Copy)]
pub struct SymmetryScore {
    pub conflicts: usize,
    pub error: f32,
    pub collisions: CollisionRisk,
    travel: f32,
}

impl SymmetryScore {
    fn is_better_than(self, other: Self) -> bool {
        self.conflicts
            .cmp(&other.conflicts)
            .then_with(|| self.collisions.conflicts.cmp(&other.collisions.conflicts))
            .then_with(|| compare_scores(self.error, other.error))
            .then_with(|| compare_scores(self.collisions.penalty, other.collisions.penalty))
            .then_with(|| self.travel.total_cmp(&other.travel))
            .is_lt()
    }
}

/// Improves the seed assignments until they mirror across the axis.
///
/// The first seed must be the shortest assignment because it sets the travel budget.
/// Returns `None` when the starting positions have no symmetry to preserve.
pub fn symmetric_assignment(
    axis: &SymmetryAxis,
    moves: Moves,
    seeds: &[Vec<usize>],
) -> Option<Vec<usize>> {
    let constraint = symmetry_constraint(axis, moves.sources)?;
    let shortest = seeds.first()?;
    let travel_budget = match axis.mode {
        SymmetryMode::Perfect => f32::INFINITY,
        SymmetryMode::Try => moves.travel_budget(shortest),
    };
    let swaps = possible_swaps(shortest.len(), &constraint.pairs);

    let mut best = shortest.clone();
    let mut best_score = symmetry_score(axis, &constraint, moves, &best);
    for seed in seeds {
        let mut assignment = seed.clone();
        let mut score = symmetry_score(axis, &constraint, moves, &assignment);
        for _ in 0..IMPROVEMENT_PASSES {
            let mut best_swap = None;
            let mut swap_score = score;
            for swap in &swaps {
                apply_swap(&mut assignment, swap);
                let candidate = symmetry_score(axis, &constraint, moves, &assignment);
                apply_swap(&mut assignment, swap);
                if candidate.travel <= travel_budget && candidate.is_better_than(swap_score) {
                    best_swap = Some(swap);
                    swap_score = candidate;
                }
            }
            let Some(best_swap) = best_swap else {
                break;
            };
            apply_swap(&mut assignment, best_swap);
            score = swap_score;
        }
        if score.is_better_than(best_score) {
            best = assignment;
            best_score = score;
        }
    }
    Some(best)
}

/// Lists swaps of two performers, then swaps of two mirrored pairs.
fn possible_swaps(count: usize, pairs: &[(usize, usize)]) -> Vec<Vec<(usize, usize)>> {
    let mut swaps = Vec::new();
    for first in 0..count {
        for second in first + 1..count {
            swaps.push(vec![(first, second)]);
        }
    }
    for (index, first) in pairs.iter().enumerate() {
        for second in &pairs[index + 1..] {
            swaps.push(vec![(first.0, second.0), (first.1, second.1)]);
        }
    }
    swaps
}

/// Applies a swap. Applying the same swap again restores the assignment.
fn apply_swap(assignment: &mut [usize], swap: &[(usize, usize)]) {
    for (first, second) in swap {
        assignment.swap(*first, *second);
    }
}

fn symmetry_constraint(axis: &SymmetryAxis, sources: &[Point]) -> Option<SymmetryConstraint> {
    let offsets: Vec<f32> = sources
        .iter()
        .map(|source| axis.offset_from(*source))
        .collect::<Option<_>>()?;
    let constraint = match axis.mode {
        SymmetryMode::Perfect => pair_everyone(axis, sources, &offsets)?,
        SymmetryMode::Try => pair_close_matches(axis, sources, &offsets)?,
    };
    let has_symmetry = !constraint.pairs.is_empty() || !constraint.centers.is_empty();
    has_symmetry.then_some(constraint)
}

/// Pairs the two halves of the formation, leaving an odd performer in the center.
fn pair_everyone(
    axis: &SymmetryAxis,
    sources: &[Point],
    offsets: &[f32],
) -> Option<SymmetryConstraint> {
    let mut ordered: Vec<usize> = (0..sources.len()).collect();
    ordered.sort_by(|a, b| offsets[*a].total_cmp(&offsets[*b]));
    let pair_count = ordered.len() / 2;
    let left = &ordered[..pair_count];
    let right = &ordered[ordered.len() - pair_count..];

    let reflected_left: Vec<Point> = left
        .iter()
        .map(|index| axis.reflect(sources[*index]))
        .collect::<Option<_>>()?;
    let right_points: Vec<Point> = right.iter().map(|index| sources[*index]).collect();
    let matches = Moves {
        sources: &reflected_left,
        targets: &right_points,
    }
    .shortest_assignment();

    Some(SymmetryConstraint {
        pairs: left
            .iter()
            .zip(matches)
            .map(|(left_index, right_rank)| (*left_index, right[right_rank]))
            .collect(),
        centers: if ordered.len() % 2 == 1 {
            vec![ordered[pair_count]]
        } else {
            vec![]
        },
        tolerance: AXIS_TOLERANCE,
    })
}

/// Pairs only the performers who already mirror each other within the axis threshold.
fn pair_close_matches(
    axis: &SymmetryAxis,
    sources: &[Point],
    offsets: &[f32],
) -> Option<SymmetryConstraint> {
    let indices_where = |matches: fn(f32) -> bool| -> Vec<usize> {
        (0..sources.len())
            .filter(|index| matches(offsets[*index]))
            .collect()
    };
    let left = indices_where(|offset| offset < -AXIS_TOLERANCE);
    let right = indices_where(|offset| offset > AXIS_TOLERANCE);
    let centers = indices_where(|offset| offset.abs() <= AXIS_TOLERANCE);

    let mut options = Vec::new();
    for left_index in &left {
        let reflected = axis.reflect(sources[*left_index])?;
        for right_index in &right {
            let distance = reflected.distance(sources[*right_index]);
            options.push((distance, *left_index, *right_index));
        }
    }
    options.sort_by(|a, b| a.0.total_cmp(&b.0));

    // Take the closest matches first. Each performer can join one pair.
    let mut used_left = BTreeSet::new();
    let mut used_right = BTreeSet::new();
    let mut pairs = Vec::new();
    for (distance, left_index, right_index) in options {
        let is_available = !used_left.contains(&left_index) && !used_right.contains(&right_index);
        if distance <= axis.threshold_steps && is_available {
            used_left.insert(left_index);
            used_right.insert(right_index);
            pairs.push((left_index, right_index));
        }
    }
    Some(SymmetryConstraint {
        pairs,
        centers,
        tolerance: axis.threshold_steps.max(0.0),
    })
}

fn symmetry_score(
    axis: &SymmetryAxis,
    constraint: &SymmetryConstraint,
    moves: Moves,
    assignment: &[usize],
) -> SymmetryScore {
    let target = |source: usize| moves.targets[assignment[source]];
    let pair_errors = constraint.pairs.iter().map(|(first, second)| {
        let mirrored = axis.reflect(target(*first)).unwrap_or(target(*first));
        mirrored.distance(target(*second))
    });
    let center_errors = constraint.centers.iter().map(|center| {
        axis.offset_from(target(*center))
            .map_or(f32::INFINITY, f32::abs)
    });

    let mut conflicts = 0;
    let mut error = 0.0;
    for source_error in pair_errors.chain(center_errors) {
        conflicts += (source_error > constraint.tolerance) as usize;
        error += source_error;
    }
    SymmetryScore {
        conflicts,
        error,
        collisions: moves.collision_risk(assignment, CompassRoute::Straight),
        travel: moves.travel(assignment),
    }
}

/// Measures how well an assignment keeps the formation's symmetry.
pub fn measure_symmetry(
    axis: &SymmetryAxis,
    moves: Moves,
    assignment: &[usize],
) -> Option<SymmetryScore> {
    let constraint = symmetry_constraint(axis, moves.sources)?;
    Some(symmetry_score(axis, &constraint, moves, assignment))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perfect_symmetry_compass_finds_mirrored_destinations() {
        let axis = SymmetryAxis {
            id: 1,
            name: "Center".into(),
            start: Point::new(10.0, 0.0),
            end: Point::new(10.0, 30.0),
            threshold_steps: 0.5,
            mode: SymmetryMode::Perfect,
        };
        let sources = [
            Point::new(5.0, 0.0),
            Point::new(15.0, 0.0),
            Point::new(7.0, 3.0),
            Point::new(13.0, 3.0),
        ];
        let targets = [
            Point::new(4.0, 12.0),
            Point::new(14.0, 20.0),
            Point::new(16.0, 12.0),
            Point::new(6.0, 20.0),
        ];
        let moves = Moves {
            sources: &sources,
            targets: &targets,
        };
        let shortest = moves.shortest_assignment();
        let assignment = symmetric_assignment(&axis, moves, &[shortest]).unwrap();
        let score = measure_symmetry(&axis, moves, &assignment).unwrap();

        assert_eq!(score.conflicts, 0);
        assert!(score.error < 0.001);
        assert_eq!(assignment.len(), sources.len());
    }

    #[test]
    fn symmetry_compass_resolves_collisions_without_breaking_symmetry() {
        let axis = SymmetryAxis {
            id: 1,
            name: "Center".into(),
            start: Point::new(10.0, 0.0),
            end: Point::new(10.0, 20.0),
            threshold_steps: 0.25,
            mode: SymmetryMode::Perfect,
        };
        let sources = [
            Point::new(6.0, 0.0),
            Point::new(14.0, 0.0),
            Point::new(6.0, 10.0),
            Point::new(14.0, 10.0),
        ];
        let targets = sources;
        let crossing = vec![2, 3, 0, 1];
        let moves = Moves {
            sources: &sources,
            targets: &targets,
        };
        let before = moves.collision_risk(&crossing, CompassRoute::Straight);
        let assignment = symmetric_assignment(&axis, moves, &[crossing]).unwrap();
        let score = measure_symmetry(&axis, moves, &assignment).unwrap();

        assert!(before.conflicts > 0);
        assert_eq!(score.conflicts, 0);
        assert_eq!(score.collisions.conflicts, 0);
        assert_eq!(assignment, vec![0, 1, 2, 3]);
    }

    #[test]
    fn try_symmetry_compass_uses_the_pairing_threshold() {
        let mut axis = SymmetryAxis {
            id: 1,
            name: "Center".into(),
            start: Point::new(10.0, 0.0),
            end: Point::new(10.0, 20.0),
            threshold_steps: 0.5,
            mode: SymmetryMode::Try,
        };
        let sources = [Point::new(6.0, 10.0), Point::new(14.0, 11.0)];

        assert!(symmetry_constraint(&axis, &sources).is_none());
        axis.threshold_steps = 1.1;
        let constraint = symmetry_constraint(&axis, &sources).unwrap();
        assert_eq!(constraint.pairs, vec![(1, 0)]);
    }

    #[test]
    fn try_symmetry_uses_the_next_closest_partner() {
        let axis = SymmetryAxis {
            id: 1,
            name: "Center".into(),
            start: Point::new(10.0, 0.0),
            end: Point::new(10.0, 20.0),
            mode: SymmetryMode::Try,
            threshold_steps: 4.0,
        };
        // The last two performers are both closest to the mirror image of the first.
        let sources = [
            Point::new(5.0, 10.0),
            Point::new(5.0, 13.5),
            Point::new(15.0, 10.0),
            Point::new(15.0, 11.0),
        ];
        let constraint = symmetry_constraint(&axis, &sources).unwrap();
        assert_eq!(constraint.pairs, [(2, 0), (3, 1)]);
    }
}
