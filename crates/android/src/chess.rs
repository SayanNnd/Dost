//! Chess from a picture: finds the board, sees where pieces stand, and chooses a move. A language model names squares wrong and plays moves
//! that do not exist, so all of this is code. Nothing here leaves the phone.
use std::time::Duration;

use chess_rs::{board::Position, engine::Engine, search::SearchLimits};
use cozy_chess::{Board, Color, File, Move, Piece, Rank, Square};
use image::RgbImage;

/// The board on the screen, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    /// The length of one side.
    pub size: f64,
}

/// What stands on a square. A picture shows this surely, and the kind of a piece only with luck.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    Nothing,
    White,
    Black,
}

/// The rows from the top of the picture, each from the left.
pub type Seen = [[Stands; 8]; 8];

fn light(pixel: &image::Rgb<u8>) -> f64 {
    0.3 * f64::from(pixel[0]) + 0.59 * f64::from(pixel[1]) + 0.11 * f64::from(pixel[2])
}

/// How surely this square of the picture is a board. The light squares differ from the dark ones, and each kind is alike.
/// It looks at the two corners of a square that have no letters, because no piece stands there.
fn fits(grey: &[f64], width: usize, height: usize, place: Place) -> f64 {
    let step = place.size / 8.0;
    let (mut sum, mut squares) = ([0.0; 2], [0.0; 2]);
    for row in 0..8 {
        for column in 0..8 {
            let kind = (row + column) % 2;
            for (right, down) in [(0.92, 0.1), (0.08, 0.9)] {
                let (x, y) = (place.x + (column as f64 + right) * step, place.y + (row as f64 + down) * step);
                let (x, y) = (x as usize, y as usize);
                if x >= width || y >= height {
                    return 0.0;
                }
                let value = grey[y * width + x];
                sum[kind] += value;
                squares[kind] += value * value;
            }
        }
    }
    let spread = |kind: usize| (squares[kind] / 64.0 - (sum[kind] / 64.0).powi(2)).max(0.0).sqrt();
    // The corner at the bottom left is dark for both players, so the squares of kind 1 are the dark ones.
    (sum[0] - sum[1]) / 64.0 / (spread(0) + spread(1) + 6.0)
}

/// The board in this picture, or None.
pub fn find(picture: &RgbImage) -> Option<Place> {
    const SMALL: f64 = 270.0;
    let (width, height) = picture.dimensions();
    let part = f64::from(width.min(height)) / SMALL;
    if part < 1.0 {
        return None;
    }
    let small = image::imageops::thumbnail(picture, (f64::from(width) / part) as u32, (f64::from(height) / part) as u32);
    let (w, h) = (small.width() as usize, small.height() as usize);
    let grey: Vec<f64> = small.pixels().map(light).collect();
    let (mut best, mut most) = (Place { x: 0.0, y: 0.0, size: 0.0 }, 0.0);
    // Most boards are as wide as the screen, or a little less.
    for size in (140..=w.min(h)).rev().step_by(3) {
        for x in (0..=w - size).step_by(3) {
            for y in (0..=h - size).step_by(3) {
                let place = Place { x: x as f64, y: y as f64, size: size as f64 };
                let fit = fits(&grey, w, h, place);
                if fit > most {
                    (best, most) = (place, fit);
                }
            }
        }
    }
    if most < 0.9 {
        return None;
    }
    // Many places near the right one fit as well. Their middle is the right one.
    let (mut sum, mut count) = ([0.0; 3], 0.0);
    let near = |n: i32| f64::from(n) * 0.5;
    let mut all = Vec::new();
    for (size, x, y) in (-10..=10).flat_map(|s| (-10..=10).flat_map(move |x| (-10..=10).map(move |y| (s, x, y)))) {
        let place = Place { x: best.x + near(x), y: best.y + near(y), size: best.size + near(size) };
        if place.x < 0.0 || place.y < 0.0 {
            continue;
        }
        let fit = fits(&grey, w, h, place);
        most = f64::max(most, fit);
        all.push((fit, place));
    }
    if most < 1.6 {
        return None;
    }
    for (_, place) in all.iter().filter(|(fit, _)| *fit > most * 0.93) {
        for (sum, value) in sum.iter_mut().zip([place.x, place.y, place.size]) {
            *sum += value;
        }
        count += 1.0;
    }
    let [x, y, size] = sum.map(|s| s / count * part);
    Some(Place { x, y, size })
}

/// What stands where. None when the two sides do not look different, so this is no game of chess.
pub fn read(picture: &RgbImage, place: Place) -> Option<Seen> {
    let step = place.size / 8.0;
    let mut lights: Vec<(f64, usize, usize)> = Vec::new();
    for row in 0..8 {
        for column in 0..8 {
            let at = |right: f64, down: f64| {
                let (x, y) = (place.x + (column as f64 + right) * step, place.y + (row as f64 + down) * step);
                picture.get_pixel((x.max(0.0) as u32).min(picture.width() - 1), (y.max(0.0) as u32).min(picture.height() - 1))
            };
            // A square can have a frame or look like stone, so it has more than one colour. No piece reaches these places, two of them beside its foot.
            let grounds = [(0.92, 0.1), (0.08, 0.9), (0.14, 0.72), (0.86, 0.72)].map(|(a, b)| *at(a, b));
            let far = |p: &image::Rgb<u8>| grounds.iter().all(|ground| (0..3).map(|c| i32::from(p[c].abs_diff(ground[c]))).sum::<i32>() > 60);
            let points = || (0..24).flat_map(|a| (0..24).map(move |b| (0.2 + f64::from(a) * 0.025, 0.2 + f64::from(b) * 0.025)));
            let drawn = points().filter(|(a, b)| far(at(*a, *b))).count();
            // A dot for a possible move is in the middle, and a piece also stands on something.
            let stands = points().filter(|(a, b)| *b > 0.7 && far(at(*a, *b))).count() > 5;
            if drawn * 100 < 576 * 17 || !stands {
                continue;
            }
            // The bright part of what is drawn, in two places: a white king can be only white lines, and a black queen can have light edges.
            let mut shades: Vec<f64> = points().map(|(a, b)| at(a, b)).filter(|p| far(p)).map(light).collect();
            shades.sort_by(f64::total_cmp);
            lights.push(((shades[shades.len() * 7 / 10] + shades[shades.len() * 17 / 20]) / 2.0, row, column));
        }
    }
    lights.sort_by(|a, b| a.0.total_cmp(&b.0));
    // The cut that leaves the two sides farthest apart, as groups. The largest gap can be inside one side: a white pawn on a light square looks darker.
    let middle = |part: &[(f64, usize, usize)]| part.iter().map(|l| l.0).sum::<f64>() / part.len() as f64;
    let cuts = (1..lights.len()).map(|at| {
        let (dark, bright) = lights.split_at(at);
        let (far, darkest) = (middle(bright) - middle(dark), bright[0].0);
        (at as f64 * bright.len() as f64 * far * far, far, darkest - dark[at - 1].0, (dark[at - 1].0 + darkest) / 2.0)
    });
    let cuts: Vec<_> = cuts.collect();
    let best = cuts.iter().map(|c| c.0).fold(0.0, f64::max);
    // Several cuts are nearly as good, and the one with the most room is the right one of them.
    let (_, apart, _, cut) = cuts.into_iter().filter(|c| c.0 > best * 0.85).max_by(|a, b| a.2.total_cmp(&b.2))?;
    if apart < 40.0 {
        return None;
    }
    let mut seen = [[Stands::Nothing; 8]; 8];
    for (value, row, column) in lights {
        seen[row][column] = if value > cut { Stands::White } else { Stands::Black };
    }
    Some(seen)
}

/// The square at this row and column of the picture. `bottom` is the side of the user.
fn square(row: usize, column: usize, bottom: Color) -> Square {
    let (file, rank) = if bottom == Color::White { (column, 7 - row) } else { (7 - column, row) };
    Square::new(File::index(file), Rank::index(rank))
}

/// The middle of a square on the screen.
pub fn middle(place: Place, square: Square, bottom: Color) -> (i32, i32) {
    let (file, rank) = (square.file() as usize, square.rank() as usize);
    let (row, column) = if bottom == Color::White { (7 - rank, file) } else { (rank, 7 - file) };
    let at = |corner: f64, n: usize| (corner + (n as f64 + 0.5) * place.size / 8.0) as i32;
    (at(place.x, column), at(place.y, row))
}

/// How many pieces have the wrong colour in the picture, or None when a piece stands where the board has none, or the other way round.
fn wrong(board: &Board, seen: &Seen, bottom: Color) -> Option<usize> {
    let mut wrong = 0;
    for (row, column) in (0..8).flat_map(|row| (0..8).map(move |column| (row, column))) {
        match (board.color_on(square(row, column, bottom)), seen[row][column]) {
            (None, Stands::Nothing) | (Some(Color::White), Stands::White) | (Some(Color::Black), Stands::Black) => {}
            (Some(_), Stands::White | Stands::Black) => wrong += 1,
            _ => return None,
        }
    }
    Some(wrong)
}

/// Where pieces stand is sure. A colour can be wrong in the picture of a piece with much decoration.
const WRONG: usize = 2;

pub fn looks_like(board: &Board, seen: &Seen, bottom: Color) -> bool {
    wrong(board, seen, bottom).is_some_and(|wrong| wrong <= WRONG)
}

pub fn moves(board: &Board) -> Vec<Move> {
    let mut all = Vec::new();
    board.generate_moves(|from| {
        all.extend(from);
        false
    });
    all
}

pub fn after(board: &Board, step: Move) -> Board {
    let mut next = board.clone();
    next.play_unchecked(step);
    next
}

/// The game goes on from this position to the one in the picture: nothing, or one move of the side that has the turn. A pawn becomes a queen.
pub fn follow(board: &Board, seen: &Seen, bottom: Color) -> Option<Board> {
    if looks_like(board, seen, bottom) {
        return Some(board.clone());
    }
    let mut found: Vec<_> = moves(board)
        .into_iter()
        .filter(|m| m.promotion.is_none_or(|p| p == Piece::Queen))
        .map(|m| after(board, m))
        .filter_map(|b| Some((wrong(&b, seen, bottom).filter(|wrong| *wrong <= WRONG)?, b)))
        .collect();
    found.sort_by_key(|(wrong, _)| *wrong);
    // A piece that can take two things leaves the same places empty. So two answers that fit as well would mean that the picture does not say which.
    let sure = found.len() == 1 || found.len() > 1 && found[0].0 < found[1].0;
    sure.then(|| found.swap_remove(0).1)
}

/// Where the user taps for this move. The library writes castling as "the king takes his rook".
pub fn taps(board: &Board, step: Move) -> (Square, Square) {
    let own = board.color_on(step.to) == board.color_on(step.from);
    if !own {
        return (step.from, step.to);
    }
    let file = if step.to.file() > step.from.file() { File::G } else { File::C };
    (step.from, Square::new(file, step.from.rank()))
}

/// "Knight g1 to f3".
pub fn words(board: &Board, step: Move) -> String {
    let (from, to) = taps(board, step);
    let name = match board.piece_on(from) {
        Some(Piece::Pawn) | None => "pawn",
        Some(Piece::Knight) => "knight",
        Some(Piece::Bishop) => "bishop",
        Some(Piece::Rook) => "rook",
        Some(Piece::Queen) => "queen",
        Some(Piece::King) => "king",
    };
    format!("{name} {from} to {to}")
}

/// The position in the words of the model for pictures: eight rows with a slash between. It counts only when each piece stands where the
/// picture shows one of that side.
pub fn from_words(rows: &str, seen: &Seen, bottom: Color) -> Option<Board> {
    let line = rows.split_whitespace().map(|w| w.trim_matches(['`', '"', '.', ','])).find(|w| w.matches('/').count() == 7)?;
    let mut lines: Vec<String> = line.split('/').map(str::to_owned).collect();
    if bottom == Color::Black {
        // The model reads the rows as they are on the screen.
        lines = lines.iter().rev().map(|row| row.chars().rev().collect()).collect();
    }
    let turn = if bottom == Color::White { "w" } else { "b" };
    let rows = lines.join("/");
    let at = |rank: usize, file: usize| {
        let row = lines.get(rank)?;
        let all: Vec<char> = row.chars().flat_map(|c| c.to_digit(10).map_or_else(|| vec![c], |n| vec!['.'; n as usize])).collect();
        all.get(file).copied()
    };
    let castles: String = [('K', 7, 7, 'R'), ('Q', 7, 0, 'R'), ('k', 0, 7, 'r'), ('q', 0, 0, 'r')]
        .into_iter()
        .filter(|(right, rank, file, rook)| at(*rank, 4) == Some(if right.is_uppercase() { 'K' } else { 'k' }) && at(*rank, *file) == Some(*rook))
        .map(|(right, ..)| right)
        .collect();
    let fen = format!("{rows} {turn} {} - 0 1", if castles.is_empty() { "-" } else { &castles });
    Board::from_fen(&fen, false).ok().filter(|board| looks_like(board, seen, bottom))
}

/// A move as chess engines write it: e2e4, e1g1 for castling, a7a8q.
fn signs(board: &Board, step: Move) -> String {
    let (from, to) = taps(board, step);
    let becomes = step.promotion.map(|piece| piece.to_string()).unwrap_or_default();
    format!("{from}{to}{becomes}")
}

/// The best move after these positions, the newest last, within this time. The engine is chess-rs, far stronger than any person. It runs on the phone.
/// It gets the way here too, because a position that comes three times is a draw.
pub fn choose(before: &[Board], time: Duration) -> Option<Move> {
    let board = before.last()?;
    // The newest positions with a known move between each two.
    let mut steps = Vec::new();
    let mut start = board;
    for pair in before.windows(2).rev() {
        let Some(step) = moves(&pair[0]).into_iter().find(|m| after(&pair[0], *m).same_position(&pair[1])) else { break };
        steps.push(signs(&pair[0], step));
        start = &pair[0];
    }
    steps.reverse();
    let mut engine = Engine::new();
    engine.set_position(Position::from_fen(&start.to_string()).ok()?, &steps).ok()?;
    let time = time.as_millis() as u64;
    let found = engine.search(SearchLimits { soft_time_ms: Some(time * 3 / 4), hard_time_ms: Some(time), ..Default::default() }, |_| {}).best_move.to_uci();
    let all = moves(board);
    all.iter().find(|m| signs(board, **m) == found).or(all.first()).copied()
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use std::time::Instant;

    use cozy_chess::GameStatus;

    use super::*;

    /// A board like in the apps: pieces with an edge, the last move in another colour, a dot for a possible move and other things around it.
    fn draw(board: &Board, bottom: Color, size: u32, corner: (u32, u32), colors: [Rgb<u8>; 2]) -> RgbImage {
        let mut picture = RgbImage::from_fn(1080, 2400, |x, y| if y < 300 { Rgb([40, 40, 48]) } else { Rgb([(x / 20) as u8 + 30, (y / 40) as u8 + 20, 60]) });
        let step = f64::from(size) / 8.0;
        for y in 0..size {
            for x in 0..size {
                let (row, column) = ((f64::from(y) / step) as usize, (f64::from(x) / step) as usize);
                let (a, b) = (f64::from(x) / step - column as f64, f64::from(y) / step - row as f64);
                let mut color = colors[(row + column) % 2];
                if (row, column) == (4, 4) || (row, column) == (6, 4) {
                    color = Rgb([(color[0] / 2) + 110, (color[1] / 2) + 110, 70]);
                }
                let away = ((a - 0.5).powi(2) + (b - 0.55).powi(2)).sqrt();
                match board.color_on(square(row, column, bottom)) {
                    Some(side) if away < 0.3 => {
                        color = match (side, away > 0.26) {
                            (Color::White, false) => Rgb([248, 248, 248]),
                            (Color::Black, false) => Rgb([70, 68, 66]),
                            (_, true) => Rgb([30, 30, 30]),
                        }
                    }
                    None if away < 0.13 && row == 3 => color = Rgb([90, 100, 80]),
                    _ => {}
                }
                picture.put_pixel(corner.0 + x, corner.1 + y, color);
            }
        }
        picture
    }

    const GREEN: [Rgb<u8>; 2] = [Rgb([235, 236, 208]), Rgb([119, 149, 86])];
    const BROWN: [Rgb<u8>; 2] = [Rgb([240, 217, 181]), Rgb([181, 136, 99])];

    #[test]
    fn finds_the_board_and_what_stands_on_it() {
        let later = Board::from_fen("r3k2r/ppp2ppp/2n5/3qp3/8/2N2N2/PPPP1PPP/R1BQ1RK1 w kq - 0 1", false).unwrap();
        for (board, bottom, size, corner, colors) in [
            (Board::default(), Color::White, 1080, (0, 560), GREEN),
            (Board::default(), Color::Black, 1040, (20, 700), BROWN),
            (later.clone(), Color::White, 1000, (40, 611), BROWN),
            (later, Color::Black, 1080, (0, 333), GREEN),
        ] {
            let picture = draw(&board, bottom, size, corner, colors);
            let start = Instant::now();
            let place = find(&picture).expect("a board");
            println!("{place:?} in {:?}", start.elapsed());
            let off = [place.x - f64::from(corner.0), place.y - f64::from(corner.1), place.size - f64::from(size)];
            assert!(off.iter().all(|o| o.abs() < 22.0), "{off:?}");
            assert!(looks_like(&board, &read(&picture, place).unwrap(), bottom), "{:?}", read(&picture, place));
        }
        let nothing = RgbImage::from_fn(1080, 2400, |x, y| Rgb([(x * 7 % 251) as u8, (y * 3 % 241) as u8, ((x + y) % 200) as u8]));
        assert_eq!(find(&nothing), None);
    }

    /// Real chess signs, from a picture of the emulator.
    #[test]
    fn reads_pieces_that_are_only_lines() {
        let picture = image::load_from_memory(include_bytes!("../tests/board.jpg")).unwrap().to_rgb8();
        let seen = read(&picture, find(&picture).unwrap()).unwrap();
        assert!(looks_like(&Board::default(), &seen, Color::White), "{seen:?}");
    }

    #[test]
    fn sees_the_move_of_the_other_side() {
        let board = after(&Board::default(), "e2e4".parse().unwrap());
        let next = after(&board, "g8f6".parse().unwrap());
        let picture = draw(&next, Color::White, 1080, (0, 560), GREEN);
        let seen = read(&picture, find(&picture).unwrap()).unwrap();
        assert_eq!(follow(&board, &seen, Color::White), Some(next.clone()));
        assert_eq!(follow(&Board::default(), &seen, Color::White), None);
        let rows = |fen: &str| from_words(fen, &seen, Color::White);
        assert!(rows("rnbqkb1r/pppppppp/5n2/8/4P3/8/PPPP1PPP/RNBQKBNR").is_some());
        assert!(rows("rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR").is_none(), "a piece in a wrong place");
    }

    #[test]
    fn castles_and_taps_like_a_person() {
        let board = Board::from_fen("4k3/8/8/8/8/8/8/4K2R w K - 0 1", false).unwrap();
        let castle = moves(&board).into_iter().find(|m| m.from == Square::E1 && m.to == Square::H1).unwrap();
        assert_eq!(taps(&board, castle), (Square::E1, Square::G1));
        let place = Place { x: 0.0, y: 100.0, size: 800.0 };
        assert_eq!(middle(place, Square::A1, Color::White), (50, 850));
        assert_eq!(middle(place, Square::A1, Color::Black), (750, 150));
    }

    #[test]
    fn takes_what_is_free_and_mates_and_wins_against_chance() {
        let play = |fen: &str| choose(&[Board::from_fen(fen, false).unwrap()], Duration::from_millis(300)).unwrap().to_string();
        assert_eq!(play("6k1/5ppp/8/8/8/8/5PPP/R5K1 w - - 0 1"), "a1a8");
        assert_eq!(play("rnb1kbnr/pppp1ppp/8/4p1q1/3P4/5N2/PPP1PPPP/RNBQKB1R w KQkq - 0 1")[2..], *"g5");
        // Black plays moves without a plan. The engine must mate, and never play a move that is not allowed.
        let (mut way, mut seed) = (vec![Board::default()], 7_usize);
        let mut board = Board::default();
        for _ in 0..120 {
            let step = choose(&way, Duration::from_millis(40)).unwrap();
            board.try_play(step).unwrap();
            way.push(board.clone());
            if board.status() != GameStatus::Ongoing {
                break;
            }
            let all = moves(&board);
            seed = seed * 31 % 10_007;
            board.play(all[seed % all.len()]);
            way.push(board.clone());
        }
        assert_eq!((board.status(), board.side_to_move()), (GameStatus::Won, Color::Black));
    }

    #[test]
    fn follows_the_game_when_the_colour_of_a_piece_is_unclear() {
        let board = after(&Board::default(), "e2e4".parse().unwrap());
        let next = after(&board, "g8f6".parse().unwrap());
        let picture = draw(&next, Color::White, 1080, (0, 560), GREEN);
        let mut seen = read(&picture, find(&picture).unwrap()).unwrap();
        seen[0][3] = Stands::White; // The black queen.
        assert_eq!(follow(&board, &seen, Color::White), Some(next.clone()));
        // The pawn can take on two sides, and the picture does not say where.
        let board = Board::from_fen("4k3/8/8/3p1p2/4P3/8/8/4K3 w - - 0 1", false).unwrap();
        let takes = after(&board, "e4d5".parse().unwrap());
        let mut seen = read(&draw(&takes, Color::White, 1080, (0, 560), GREEN), Place { x: 0.0, y: 560.0, size: 1080.0 }).unwrap();
        assert_eq!(follow(&board, &seen, Color::White), Some(takes));
        seen[3][3] = Stands::Black;
        assert_eq!(follow(&board, &seen, Color::White), None);
    }
}
