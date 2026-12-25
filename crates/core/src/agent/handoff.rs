//! Some steps belong to the user: a sign-in, a code, a CAPTCHA, an approval on the phone. The agent calls this tool,
//! the task waits, and the user says when to go on. The gate answers the call, so the tool itself never runs.
use serde_json::json;

use super::tool::{Output, Tool};

pub const WAIT_FOR_USER: &str = "wait_for_user";

pub fn wait_for_user() -> Tool {
    Tool::new(
        WAIT_FOR_USER,
        "Pause when only the user can do the next step: a sign-in, a password, an OTP, a CAPTCHA, an approval on another device, or a choice between accounts. Say what the user must do. You get the new view when they are ready. Do not try to sign in again and again.",
        json!({ "need": { "type": "string", "description": "What the user must do, in one short English sentence, for example: Please sign in to IRCTC." } }),
        &["need"],
        async |_| Ok(Output::default()),
    )
}

/// What the model gets when the user answers with words of their own, for example "use my account and do it yourself".
pub fn own_words(text: &str) -> String {
    format!(
        "The user said: \"{text}\". If they told you to use their account, use the one that is already signed in on this computer, \
         or the saved account that the browser or the program offers. If more than one account fits, ask which one. Never type a password or a code. \
         For a password, a code, a CAPTCHA or an approval on a device, call {WAIT_FOR_USER} again."
    )
}
