//! What must be true for every page of Dost.
use std::fs;

/// A normal form that goes before its script is ready loads the page again, with all its fields in the address. So the API key was in the
/// history of Chrome. A form for a dialog, outside of one, does nothing by itself.
#[test]
fn no_form_can_put_a_key_into_the_address() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for page in ["ui/app.html", "ui/overlay.html", "extension/setup/setup.html", "extension/panel/panel.html"] {
        let text = fs::read_to_string(format!("{root}/{page}")).unwrap();
        let forms: Vec<_> = text.split("<form").skip(1).collect();
        assert!(!forms.is_empty(), "{page}");
        for form in forms {
            assert!(form.starts_with(" method=\"dialog\""), "{page}: <form{}", form.lines().next().unwrap_or_default());
        }
    }
}
