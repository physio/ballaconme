//! Optimal assignment: pairing rows with columns (person tracks with people found in a frame)
//! so that as many pairs as possible are made, and among those pairings the total cost is the
//! smallest.

/// Pairs each row of `costs` with at most one column, and each column with at most one row,
/// where `costs[row][column]` is the cost of the pair, or `None` when they cannot be paired.
///
/// The pairing makes as many pairs as possible, and of those pairings it has the smallest total
/// cost (the Hungarian method). Returns, for each row, its column or `None`. Rows of different
/// lengths count the missing columns as pairs that cannot be made. Costs are expected finite and
/// non-negative; a cost that is not counts as a pair that cannot be made.
pub fn optimal_assignment(costs: &[Vec<Option<f32>>]) -> Vec<Option<usize>> {
    let rows = costs.len();
    let columns = costs.iter().map(Vec::len).max().unwrap_or(0);
    let size = rows.max(columns);
    if size == 0 {
        return Vec::new();
    }
    let cost_of = |row: usize, column: usize| -> Option<f64> {
        costs
            .get(row)?
            .get(column)
            .copied()
            .flatten()
            .filter(|cost| cost.is_finite() && *cost >= 0.0)
            .map(f64::from)
    };
    // A pair that cannot be made costs more than every pair that can, all taken together, so
    // that the fewest such pairs are made: as many real pairs as possible.
    let allowed_total: f64 = (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (row, column)))
        .filter_map(|(row, column)| cost_of(row, column))
        .sum();
    let forbidden = allowed_total + 1.0;
    // Padding rows and columns cost nothing: they stand for being left unpaired.
    let cost = |row: usize, column: usize| -> f64 {
        if row >= rows || column >= columns {
            0.0
        } else {
            cost_of(row, column).unwrap_or(forbidden)
        }
    };

    // The Hungarian method with potentials, on a square matrix, indices from 1 (0 is the
    // virtual start column).
    let mut row_potential = vec![0.0_f64; size + 1];
    let mut column_potential = vec![0.0_f64; size + 1];
    let mut row_of_column = vec![0_usize; size + 1];
    let mut previous = vec![0_usize; size + 1];
    for row in 1..=size {
        row_of_column[0] = row;
        let mut column = 0_usize;
        let mut least = vec![f64::INFINITY; size + 1];
        let mut used = vec![false; size + 1];
        loop {
            used[column] = true;
            let current_row = row_of_column[column];
            let mut delta = f64::INFINITY;
            let mut next = 0_usize;
            for candidate in 1..=size {
                if used[candidate] {
                    continue;
                }
                let reduced = cost(current_row - 1, candidate - 1)
                    - row_potential[current_row]
                    - column_potential[candidate];
                if reduced < least[candidate] {
                    least[candidate] = reduced;
                    previous[candidate] = column;
                }
                if least[candidate] < delta {
                    delta = least[candidate];
                    next = candidate;
                }
            }
            for candidate in 0..=size {
                if used[candidate] {
                    row_potential[row_of_column[candidate]] += delta;
                    column_potential[candidate] -= delta;
                } else {
                    least[candidate] -= delta;
                }
            }
            column = next;
            if row_of_column[column] == 0 {
                break;
            }
        }
        loop {
            let before = previous[column];
            row_of_column[column] = row_of_column[before];
            column = before;
            if column == 0 {
                break;
            }
        }
    }

    let mut assigned = vec![None; rows];
    for (column, &row) in row_of_column.iter().enumerate().skip(1) {
        if row >= 1 && row <= rows && column <= columns && cost_of(row - 1, column - 1).is_some() {
            assigned[row - 1] = Some(column - 1);
        }
    }
    assigned
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_each_row_with_its_cheapest_column_when_they_differ() {
        let costs = vec![vec![Some(0.1), Some(0.9)], vec![Some(0.8), Some(0.2)]];
        assert_eq!(optimal_assignment(&costs), vec![Some(0), Some(1)]);
    }

    #[test]
    fn prefers_the_smallest_total_over_the_nearest_pair_first() {
        // Nearest first would pair row 0 with column 0 (0.1) and leave row 1 with column 1
        // (1.0): 1.1 in all. Crossing over costs 0.2 + 0.3 = 0.5.
        let costs = vec![vec![Some(0.1), Some(0.2)], vec![Some(0.3), Some(1.0)]];
        assert_eq!(optimal_assignment(&costs), vec![Some(1), Some(0)]);
    }

    #[test]
    fn makes_as_many_pairs_as_possible_before_the_smallest_total() {
        // Row 1 can only take column 0; row 0 takes column 1, although column 0 is cheaper.
        let costs = vec![vec![Some(0.1), Some(0.4)], vec![Some(0.3), None]];
        assert_eq!(optimal_assignment(&costs), vec![Some(1), Some(0)]);
    }

    #[test]
    fn leaves_rows_and_columns_unpaired_when_nothing_fits() {
        let costs = vec![vec![None, None], vec![Some(0.5), None]];
        assert_eq!(optimal_assignment(&costs), vec![None, Some(0)]);
        assert_eq!(optimal_assignment(&[vec![None]]), vec![None]);
    }

    #[test]
    fn handles_more_rows_than_columns_and_more_columns_than_rows() {
        let tall = vec![vec![Some(0.5)], vec![Some(0.1)], vec![Some(0.3)]];
        assert_eq!(optimal_assignment(&tall), vec![None, Some(0), None]);
        let wide = vec![vec![Some(0.5), Some(0.1), Some(0.3)]];
        assert_eq!(optimal_assignment(&wide), vec![Some(1)]);
    }

    #[test]
    fn treats_rows_of_different_lengths_as_missing_pairs() {
        let ragged = vec![vec![Some(0.2)], vec![Some(0.1), Some(0.4)]];
        assert_eq!(optimal_assignment(&ragged), vec![Some(0), Some(1)]);
    }

    #[test]
    fn assigns_nothing_without_rows_or_columns() {
        assert_eq!(optimal_assignment(&[]), Vec::<Option<usize>>::new());
        assert_eq!(
            optimal_assignment(&[Vec::new(), Vec::new()]),
            vec![None, None]
        );
    }

    #[test]
    fn ignores_costs_that_are_not_finite_or_negative() {
        let costs = vec![
            vec![Some(f32::NAN), Some(0.5)],
            vec![Some(-1.0), Some(f32::INFINITY)],
        ];
        assert_eq!(optimal_assignment(&costs), vec![Some(1), None]);
    }

    #[test]
    fn breaks_ties_with_a_complete_pairing() {
        let costs = vec![vec![Some(0.0); 3]; 3];
        let assigned = optimal_assignment(&costs);
        let mut columns: Vec<usize> = assigned.iter().map(|column| column.unwrap()).collect();
        columns.sort_unstable();
        assert_eq!(columns, vec![0, 1, 2]);
    }
}
