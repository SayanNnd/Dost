use dost_desktop::pictures::{Found, each_move, is_another, is_over, put_in_places};
use serde_json::{Value, json};

fn thing(words: &str, x: i32, y: i32, side: i32) -> Found {
    Found { x, y, area: json!({ "x": x - side / 2, "y": y - side / 2, "width": side, "height": side }), words: words.into() }
}

fn names(things: &[Found]) -> Vec<&str> {
    things.iter().map(|thing| thing.words.as_str()).collect()
}

#[test]
fn a_piece_that_stands_in_a_square_says_so() {
    let mut squares = Vec::new();
    let mut before = [thing("brown box", 150, 530, 80), thing("empty square, row 1 col 1", 145, 205, 110), thing("empty square, row 1 col 2", 255, 205, 110)];
    put_in_places(&mut before, &mut squares);
    assert_eq!(names(&before)[0], "brown box");
    assert_eq!(squares.len(), 2);
    // The look model forgot to say that the box is in the grid now.
    let mut after = [
        thing("brown square", 147, 203, 84),
        thing("Empty square, row 1 col 2", 256, 206, 108),
        thing("blue wheel, already in row 1 col 2", 255, 205, 80),
        thing("the whole grid", 150, 210, 400),
        thing("red flag", 470, 530, 80),
    ];
    put_in_places(&mut after, &mut squares);
    assert_eq!(
        names(&after),
        ["brown square, already in row 1 col 1", "Empty square, row 1 col 2", "blue wheel, already in row 1 col 2", "the whole grid", "red flag"]
    );
    assert_eq!(squares.len(), 2, "the same squares, a little moved");
}

#[test]
fn the_end_of_a_game_is_seen_in_its_words() {
    for over in ["The window shows CART LEVEL 1 and LEVEL DONE.", "Level 3 complete! Next.", "Game over. Try again.", "You win", "The puzzle is finished."] {
        assert!(is_over(over), "{over}");
    }
    for on in ["CART LEVEL 1. Put all 3 parts in the grid.", "The level is not complete.", "A level over the sea.", "Choose a level.", "Parts are missing."] {
        assert!(!is_over(on), "{on}");
    }
}

#[test]
fn another_screen_changes_much_and_a_moved_piece_does_not() {
    let screen = vec![200u8; 2560];
    let mut moved = screen.clone();
    moved[..100].fill(20);
    assert!(!is_another(&screen, &moved));
    assert!(is_another(&screen, &[20; 2560]) && is_another(&[], &screen));
}

#[test]
fn several_moves_are_clicks_and_drags() {
    let read = |moves: Value| each_move(json!({ "moves": moves }).as_object().unwrap());
    let list = json!([{ "from": "[90001] box", "to": "[90004] square" }, { "from": "[90002] START" }, { "from": 90003, "to": "" }]);
    let right = vec![vec![json!("[90001] box"), json!("[90004] square")], vec![json!("[90002] START")], vec![json!(90003)]];
    assert_eq!(read(list.clone()).unwrap(), right);
    assert_eq!(read(list.to_string().into()).unwrap(), right, "a list as a text");
    for wrong in [json!([]), json!(null), json!("no list"), json!([{ "to": "[90004] square" }]), json!([{ "from": "a" }, {}])] {
        assert!(read(wrong.clone()).is_err(), "{wrong}");
    }
}
