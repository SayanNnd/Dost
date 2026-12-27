//! What the tools showed in this conversation. A question of the user in between gets its answer from here, and from nothing else.
use super::{
    doubt::{view_of, window_of},
    run::RUN_COMMAND,
    sums::CALCULATE,
    tool::{Output, cut},
};

/// How many windows and pages stay, each with its newest view.
const VIEWS: usize = 8;
/// How many other results stay: a search, a page that Dost read, a note.
const RESULTS: usize = 10;
const VIEW_LETTERS: usize = 5000;
const RESULT_LETTERS: usize = 3000;

struct Piece {
    /// The window or page of a view. A result of another tool has none.
    place: Option<String>,
    text: String,
}

#[derive(Default)]
pub struct Seen(Vec<Piece>);

impl Seen {
    pub fn add(&mut self, tool: &str, output: &Output) {
        let (place, text) = if output.view {
            (Some(window_of(&output.text)), cut(view_of(&output.text), VIEW_LETTERS))
        } else if ["look_up", "read_website", "note", RUN_COMMAND, "look_at_screen", CALCULATE].contains(&tool) || tool.contains("github") {
            (None, format!("{tool}: {}", cut(&output.text, RESULT_LETTERS)))
        } else {
            return;
        };
        self.push(Piece { place, text });
    }

    /// What Dost told the user. It helps with "and the due date?".
    pub fn told(&mut self, question: &str, answer: &str) {
        self.push(Piece { place: None, text: format!("The user asked: {question}\nYou answered: {answer}") });
    }

    fn push(&mut self, piece: Piece) {
        self.0.retain(|old| if piece.place.is_some() { old.place != piece.place } else { old.place.is_some() || old.text != piece.text });
        self.0.push(piece);
        for (views, most) in [(true, VIEWS), (false, RESULTS)] {
            if self.0.iter().filter(|p| p.place.is_some() == views).count() > most
                && let Some(oldest) = self.0.iter().position(|p| p.place.is_some() == views)
            {
                self.0.remove(oldest);
            }
        }
    }

    /// The newest pieces that fit, the oldest of them first.
    pub fn words(&self, room: usize) -> String {
        let mut left = room;
        let from = self.0.iter().rposition(|piece| {
            let letters = piece.text.chars().count();
            let full = letters > left;
            left = left.saturating_sub(letters);
            full
        });
        self.0[from.map_or(0, |i| i + 1)..].iter().map(|piece| piece.text.as_str()).collect::<Vec<_>>().join("\n\n---\n\n")
    }
}
