//! Finds the part of a window that no item and no text covers. In a game that is the game itself, also when the page around it has many buttons.

const COLUMNS: usize = 64;
const ROWS: usize = 40;

/// Left, top, right and bottom.
pub type Area = [i32; 4];

/// The largest free rectangle, when it is large enough to matter.
pub fn largest(all: Area, used: &[Area]) -> Option<Area> {
    let (width, height) = (all[2] - all[0], all[3] - all[1]);
    if width < 200 || height < 150 {
        return None;
    }
    let x = |column: usize| all[0] + (column as i32 * width) / COLUMNS as i32;
    let y = |row: usize| all[1] + (row as i32 * height) / ROWS as i32;
    let mut free = [[true; COLUMNS]; ROWS];
    for (row, cells) in free.iter_mut().enumerate() {
        for (column, cell) in cells.iter_mut().enumerate() {
            let (left, top, right, bottom) = (x(column), y(row), x(column + 1), y(row + 1));
            *cell = !used.iter().any(|u| u[0] < right && left < u[2] && u[1] < bottom && top < u[3]);
        }
    }
    // For each row: how many free cells are above each other, and the widest block of that height.
    let mut high = [0usize; COLUMNS];
    let (mut best, mut size) = ([0; 4], 0);
    for (row, cells) in free.iter().enumerate() {
        for (h, cell) in high.iter_mut().zip(cells) {
            *h = if *cell { *h + 1 } else { 0 };
        }
        for from in 0..COLUMNS {
            let mut low = usize::MAX;
            for (to, h) in high.iter().enumerate().skip(from) {
                low = low.min(*h);
                if low == 0 {
                    break;
                }
                if low * (to + 1 - from) > size {
                    size = low * (to + 1 - from);
                    best = [x(from), y(row + 1 - low), x(to + 1), y(row + 1)];
                }
            }
        }
    }
    let large = size * 100 >= COLUMNS * ROWS * 30 && best[2] - best[0] >= 200 && best[3] - best[1] >= 150;
    large.then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_a_game_between_the_buttons_of_its_page_and_nothing_in_a_page_of_text() {
        // The game is 1280 x 678. Buttons are under it and on its right.
        let mut used: Vec<Area> = (0..8).map(|i| [185 + i * 46, 773, 223 + i * 46, 811]).collect();
        used.extend((0..7).map(|i| [1535, 220 + i * 68, 1587, 272 + i * 68]));
        let game = largest([0, 0, 1600, 900], &used).unwrap();
        assert!(game[0] <= 168 && game[1] <= 84 && game[2] >= 1448 && game[3] >= 740, "{game:?}");

        let text: Vec<Area> = (0..20).map(|i| [300, 60 + i * 42, 1300, 90 + i * 42]).collect();
        assert_eq!(largest([0, 0, 1600, 900], &text), None);
        assert_eq!(largest([0, 0, 100, 100], &[]), None);
    }
}
