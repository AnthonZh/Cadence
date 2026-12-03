//! Matches performers to formation spots.
//!
//! An assignment lists the target index for each source, in source order.

use crate::model::Point;
use std::cmp::Ordering;

const CLEARANCE_STEPS: f32 = 2.0;
/// How much farther than the shortest plan a safer plan may travel.
const TRAVEL_BUDGET: f32 = 1.35;
const MINIMUM_EXTRA_TRAVEL: f32 = 4.0;
pub const IMPROVEMENT_PASSES: usize = 6;
const SCORE_TOLERANCE: f32 = 0.0001;
const CURVE_LENGTH_SAMPLES: usize = 16;
const CURVE_COLLISION_SAMPLES: usize = 24;

#[derive(Clone, Copy, PartialEq)]
pub enum CompassRoute {
    Straight,
    /// Bends sideways by this fraction of the move's length.
    Curve(f32),
}

impl CompassRoute {
    pub fn point_at(self, source: Point, target: Point, t: f32) -> Point {
        let bend = match self {
            Self::Straight => return source.lerp(target, t),
            Self::Curve(bend) => bend,
        };
        let delta = target - source;
        if source.distance(target) <= f32::EPSILON {
            return source;
        }
        let control = Point::new(
            (source.x + target.x) * 0.5 - delta.y * bend,
            (source.y + target.y) * 0.5 + delta.x * bend,
        );
        let inverse = 1.0 - t;
        let point = source * (inverse * inverse) + control * (2.0 * inverse * t) + target * (t * t);
        point.clamped_to_field()
    }

    pub fn length(self, source: Point, target: Point) -> f32 {
        if self == Self::Straight {
            return source.distance(target);
        }
        let mut previous = source;
        let mut length = 0.0;
        for step in 1..=CURVE_LENGTH_SAMPLES {
            let t = step as f32 / CURVE_LENGTH_SAMPLES as f32;
            let point = self.point_at(source, target, t);
            length += previous.distance(point);
            previous = point;
        }
        length
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CollisionRisk {
    pub conflicts: usize,
    /// Grows with how far each pair intrudes on the required clearance.
    pub penalty: f32,
}

#[derive(Clone, Copy)]
struct CollisionScore {
    risk: CollisionRisk,
    travel: f32,
}

impl CollisionScore {
    fn is_better_than(self, other: Self) -> bool {
        self.risk
            .conflicts
            .cmp(&other.risk.conflicts)
            .then_with(|| compare_scores(self.risk.penalty, other.risk.penalty))
            .then_with(|| self.travel.total_cmp(&other.travel))
            .is_lt()
    }
}

/// Orders two scores, treating differences within the tolerance as a tie.
pub fn compare_scores(a: f32, b: f32) -> Ordering {
    if a < b - SCORE_TOLERANCE {
        Ordering::Less
    } else if (a - b).abs() <= SCORE_TOLERANCE {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// The starting positions and the spots they need to reach. Both have the same length.
#[derive(Clone, Copy)]
pub struct Moves<'a> {
    pub sources: &'a [Point],
    pub targets: &'a [Point],
}

impl Moves<'_> {
    /// Minimizes the total distance traveled.
    pub fn shortest_assignment(self) -> Vec<usize> {
        minimum_cost_assignment(&self.distances())
    }

    /// Minimizes the longest individual move, then the total distance.
    pub fn even_assignment(self) -> Vec<usize> {
        let distances = self.distances();
        let mut limits: Vec<f32> = distances.iter().flatten().copied().collect();
        limits.sort_by(f32::total_cmp);
        limits.dedup_by(|a, b| (*a - *b).abs() < f32::EPSILON);

        // Find the smallest limit that still lets everyone reach a spot.
        let mut low = 0;
        let mut high = limits.len().saturating_sub(1);
        while low < high {
            let middle = (low + high) / 2;
            if can_match_within(&distances, limits[middle]) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        let limit = limits.get(low).copied().unwrap_or(0.0);

        // Make every longer move too expensive to choose.
        let penalty = distances.iter().flatten().copied().sum::<f32>() + 1_000_000.0;
        let costs: Vec<Vec<f32>> = distances
            .iter()
            .map(|row| {
                row.iter()
                    .map(|distance| {
                        if *distance <= limit + f32::EPSILON {
                            *distance
                        } else {
                            penalty + *distance
                        }
                    })
                    .collect()
            })
            .collect();
        minimum_cost_assignment(&costs)
    }

    /// Keeps performers in the same order along the formation's longest direction.
    pub fn ordered_assignment(self) -> Vec<usize> {
        let source_order = order_along_longest_span(self.sources);
        let mut target_order = order_along_longest_span(self.targets);
        let assign_in_order = |target_order: &[usize]| {
            let mut assignment = vec![0; self.sources.len()];
            for (source, target) in source_order.iter().zip(target_order) {
                assignment[*source] = *target;
            }
            assignment
        };

        let forward = assign_in_order(&target_order);
        target_order.reverse();
        let reversed = assign_in_order(&target_order);
        if self.travel(&forward) <= self.travel(&reversed) {
            forward
        } else {
            reversed
        }
    }

    /// Improves the seed assignments by swapping targets until fewer paths conflict.
    ///
    /// The first seed must be the shortest assignment because it sets the travel budget.
    pub fn collision_avoiding_assignment(self, seeds: &[Vec<usize>]) -> Vec<usize> {
        let mut best = seeds.first().cloned().unwrap_or_default();
        let mut best_score = self.collision_score(&best);
        let travel_budget = self.travel_budget(&best);
        for seed in seeds {
            let mut assignment = seed.clone();
            let mut score = self.collision_score(&assignment);
            for _ in 0..IMPROVEMENT_PASSES {
                let mut best_swap = None;
                let mut swap_score = score;
                for first in 0..assignment.len() {
                    for second in first + 1..assignment.len() {
                        let travel =
                            self.travel_after_swap(&assignment, score.travel, first, second);
                        if travel > travel_budget {
                            continue;
                        }
                        let candidate = CollisionScore {
                            risk: self.risk_after_swap(&assignment, score.risk, first, second),
                            travel,
                        };
                        if candidate.is_better_than(swap_score) {
                            best_swap = Some((first, second));
                            swap_score = candidate;
                        }
                    }
                }
                let Some((first, second)) = best_swap else {
                    break;
                };
                assignment.swap(first, second);
                score = swap_score;
            }
            if score.is_better_than(best_score) {
                best = assignment;
                best_score = score;
            }
        }
        best
    }

    pub fn travel(self, assignment: &[usize]) -> f32 {
        self.sources
            .iter()
            .zip(assignment)
            .map(|(source, target)| source.distance(self.targets[*target]))
            .sum()
    }

    pub fn travel_budget(self, shortest: &[usize]) -> f32 {
        let shortest_travel = self.travel(shortest);
        (shortest_travel * TRAVEL_BUDGET).max(shortest_travel + MINIMUM_EXTRA_TRAVEL)
    }

    pub fn collision_risk(self, assignment: &[usize], route: CompassRoute) -> CollisionRisk {
        let mut total = CollisionRisk::default();
        for first in 0..self.sources.len() {
            for second in first + 1..self.sources.len() {
                let pair = self.pair_risk(
                    (first, assignment[first]),
                    (second, assignment[second]),
                    route,
                );
                total.conflicts += pair.conflicts;
                total.penalty += pair.penalty;
            }
        }
        total
    }

    fn distances(self) -> Vec<Vec<f32>> {
        self.sources
            .iter()
            .map(|source| {
                self.targets
                    .iter()
                    .map(|target| source.distance(*target))
                    .collect()
            })
            .collect()
    }

    fn collision_score(self, assignment: &[usize]) -> CollisionScore {
        CollisionScore {
            risk: self.collision_risk(assignment, CompassRoute::Straight),
            travel: self.travel(assignment),
        }
    }

    fn travel_after_swap(
        self,
        assignment: &[usize],
        travel: f32,
        first: usize,
        second: usize,
    ) -> f32 {
        let distance =
            |source: usize, target: usize| self.sources[source].distance(self.targets[target]);
        travel - distance(first, assignment[first]) - distance(second, assignment[second])
            + distance(first, assignment[second])
            + distance(second, assignment[first])
    }

    /// Updates the risk for one swap without comparing every pair of paths again.
    fn risk_after_swap(
        self,
        assignment: &[usize],
        risk: CollisionRisk,
        first: usize,
        second: usize,
    ) -> CollisionRisk {
        let first_target = assignment[first];
        let second_target = assignment[second];
        let mut conflict_change = 0_i32;
        let mut penalty_change = 0.0;
        let mut replace_pair = |old: [(usize, usize); 2], new: [(usize, usize); 2]| {
            let old = self.pair_risk(old[0], old[1], CompassRoute::Straight);
            let new = self.pair_risk(new[0], new[1], CompassRoute::Straight);
            conflict_change += new.conflicts as i32 - old.conflicts as i32;
            penalty_change += new.penalty - old.penalty;
        };
        replace_pair(
            [(first, first_target), (second, second_target)],
            [(first, second_target), (second, first_target)],
        );
        for (other, other_target) in assignment.iter().copied().enumerate() {
            if other == first || other == second {
                continue;
            }
            let other_move = (other, other_target);
            replace_pair(
                [(first, first_target), other_move],
                [(first, second_target), other_move],
            );
            replace_pair(
                [(second, second_target), other_move],
                [(second, first_target), other_move],
            );
        }

        CollisionRisk {
            conflicts: (risk.conflicts as i32 + conflict_change).max(0) as usize,
            penalty: (risk.penalty + penalty_change).max(0.0),
        }
    }

    /// Measures how close two moves come. Each move is a source index and a target index.
    fn pair_risk(
        self,
        first: (usize, usize),
        second: (usize, usize),
        route: CompassRoute,
    ) -> CollisionRisk {
        let (source_a, target_a) = (self.sources[first.0], self.targets[first.1]);
        let (source_b, target_b) = (self.sources[second.0], self.targets[second.1]);
        let closest = match route {
            CompassRoute::Straight => {
                closest_straight_approach(source_a, target_a, source_b, target_b)
            }
            CompassRoute::Curve(_) => (0..=CURVE_COLLISION_SAMPLES)
                .map(|step| {
                    let t = step as f32 / CURVE_COLLISION_SAMPLES as f32;
                    route
                        .point_at(source_a, target_a, t)
                        .distance(route.point_at(source_b, target_b, t))
                })
                .fold(f32::INFINITY, f32::min),
        };
        let shortfall = (CLEARANCE_STEPS - closest).max(0.0);
        CollisionRisk {
            conflicts: (shortfall > 0.0) as usize,
            penalty: shortfall * shortfall,
        }
    }
}

/// Returns the smallest distance between two performers who move at constant speed.
fn closest_straight_approach(
    source_a: Point,
    target_a: Point,
    source_b: Point,
    target_b: Point,
) -> f32 {
    let start = source_a - source_b;
    let velocity = (target_a - source_a) - (target_b - source_b);
    let speed_squared = velocity.x * velocity.x + velocity.y * velocity.y;
    let time = if speed_squared <= f32::EPSILON {
        0.0
    } else {
        (-(start.x * velocity.x + start.y * velocity.y) / speed_squared).clamp(0.0, 1.0)
    };
    (start + velocity * time).distance(Point::default())
}

/// Sorts point indices along the line between the two points farthest apart.
fn order_along_longest_span(points: &[Point]) -> Vec<usize> {
    let mut indices: Vec<usize> = (0..points.len()).collect();
    let longest_span = (0..points.len())
        .flat_map(|a| (a + 1..points.len()).map(move |b| (points[a], points[b])))
        .max_by(|(a1, b1), (a2, b2)| a1.distance(*b1).total_cmp(&a2.distance(*b2)));
    let Some((start, end)) = longest_span else {
        return indices;
    };

    let direction = end - start;
    let projection = |index: usize| points[index].x * direction.x + points[index].y * direction.y;
    indices.sort_by(|a, b| projection(*a).total_cmp(&projection(*b)));
    indices
}

/// Checks whether every source can take its own target without exceeding the limit.
fn can_match_within(distances: &[Vec<f32>], limit: f32) -> bool {
    // Claims a target, moving its current owner to another target when possible.
    fn claim_target(
        source: usize,
        distances: &[Vec<f32>],
        limit: f32,
        seen: &mut [bool],
        owners: &mut [Option<usize>],
    ) -> bool {
        for target in 0..distances.len() {
            if seen[target] || distances[source][target] > limit + f32::EPSILON {
                continue;
            }
            seen[target] = true;
            if owners[target]
                .is_none_or(|owner| claim_target(owner, distances, limit, seen, owners))
            {
                owners[target] = Some(source);
                return true;
            }
        }
        false
    }

    let mut owners = vec![None; distances.len()];
    (0..distances.len()).all(|source| {
        let mut seen = vec![false; distances.len()];
        claim_target(source, distances, limit, &mut seen, &mut owners)
    })
}

/// Solves a square assignment problem with the Hungarian algorithm.
///
/// Rows and columns are numbered from one inside the solver. Index zero marks an
/// unmatched column and the start of each search.
fn minimum_cost_assignment(costs: &[Vec<f32>]) -> Vec<usize> {
    let count = costs.len();
    let mut row_potential = vec![0.0_f32; count + 1];
    let mut column_potential = vec![0.0_f32; count + 1];
    let mut matched_row = vec![0_usize; count + 1];
    let mut previous_column = vec![0_usize; count + 1];
    for new_row in 1..=count {
        matched_row[0] = new_row;
        let mut column = 0;
        let mut slack = vec![f32::INFINITY; count + 1];
        let mut visited = vec![false; count + 1];

        // Grow the search until it reaches a column that has no row.
        loop {
            visited[column] = true;
            let row = matched_row[column];
            let mut smallest_slack = f32::INFINITY;
            let mut next_column = 0;
            for candidate in 1..=count {
                if visited[candidate] {
                    continue;
                }
                let reduced_cost = costs[row - 1][candidate - 1]
                    - row_potential[row]
                    - column_potential[candidate];
                if reduced_cost < slack[candidate] {
                    slack[candidate] = reduced_cost;
                    previous_column[candidate] = column;
                }
                if slack[candidate] < smallest_slack {
                    smallest_slack = slack[candidate];
                    next_column = candidate;
                }
            }
            for other in 0..=count {
                if visited[other] {
                    row_potential[matched_row[other]] += smallest_slack;
                    column_potential[other] -= smallest_slack;
                } else {
                    slack[other] -= smallest_slack;
                }
            }
            column = next_column;
            if matched_row[column] == 0 {
                break;
            }
        }

        // Shift each match back along the path to make room for the new row.
        while column != 0 {
            let previous = previous_column[column];
            matched_row[column] = matched_row[previous];
            column = previous;
        }
    }

    let mut assignment = vec![0; count];
    for column in 1..=count {
        assignment[matched_row[column] - 1] = column - 1;
    }
    assignment
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_effort_reduces_the_longest_move() {
        let sources = [
            Point::new(3.0, 3.0),
            Point::new(1.0, 5.0),
            Point::new(4.0, 5.0),
        ];
        let targets = [
            Point::new(0.0, 4.0),
            Point::new(4.0, 1.0),
            Point::new(2.0, 2.0),
        ];
        let moves = Moves {
            sources: &sources,
            targets: &targets,
        };
        let shortest = moves.shortest_assignment();
        let even = moves.even_assignment();
        let maximum = |assignment: &[usize]| {
            sources
                .iter()
                .enumerate()
                .map(|(index, source)| source.distance(targets[assignment[index]]))
                .fold(0.0, f32::max)
        };

        assert_eq!(shortest, vec![2, 0, 1]);
        assert_eq!(even, vec![1, 0, 2]);
        assert!(maximum(&even) < maximum(&shortest));
    }

    #[test]
    fn collision_plan_swaps_crossing_paths_when_a_clear_option_exists() {
        let sources = [Point::new(0.0, 0.0), Point::new(10.0, 0.0)];
        let targets = [Point::new(10.0, 0.0), Point::new(0.0, 0.0)];
        let crossing = vec![0, 1];
        let moves = Moves {
            sources: &sources,
            targets: &targets,
        };
        let before = moves.collision_risk(&crossing, CompassRoute::Straight);
        let safe = moves.collision_avoiding_assignment(&[crossing]);
        let after = moves.collision_risk(&safe, CompassRoute::Straight);

        assert_eq!(before.conflicts, 1);
        assert_eq!(safe, vec![1, 0]);
        assert_eq!(after.conflicts, 0);
    }

    #[test]
    fn compass_matching_minimizes_total_travel() {
        let sources = [Point::new(9.0, 0.0), Point::new(1.0, 0.0)];
        let targets = [Point::new(0.0, 0.0), Point::new(10.0, 0.0)];
        let moves = Moves {
            sources: &sources,
            targets: &targets,
        };
        assert_eq!(moves.shortest_assignment(), vec![1, 0]);
    }
}
