//! A short report about problems, for the person who helps. It stays on this computer until the user copies it.
//! It has no words of the user, no text from the screen, no sound and no key: only names of actions, times and kinds of errors.
use std::{collections::VecDeque, time::Instant};

use dost_core::{
    agent::run::{Step, StepState},
    engine::Event,
    later::local,
    rt,
    settings::Settings,
    timing::PARTS,
};
use dost_driver::rules::{parse_keys, writes};
use serde_json::json;
use tauri::AppHandle;

const LINES: usize = 80;

#[derive(Default)]
pub struct Report {
    lines: VecDeque<String>,
    running: Option<(String, Instant)>,
    /// What the parts of the present step took together: a step can need two pictures.
    parts: Vec<(&'static str, u64)>,
}

/// What kind of problem a message is about. The message itself can have words from the screen, so it does not go in.
fn kind(message: &str) -> &'static str {
    let message = message.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| message.contains(w));
    if has(&["may not use the microphone"]) {
        "microphone: no permission"
    } else if has(&["no microphone"]) {
        "microphone: none found"
    } else if has(&["microphone"]) {
        "microphone: busy or broken"
    } else if has(&["credit"]) {
        "Sarvam: no credits"
    } else if has(&["key"]) {
        "Sarvam: the key"
    } else if has(&["busy", "429", "too many"]) {
        "Sarvam: busy"
    } else if has(&["driver"]) {
        "the driver"
    } else if has(&["internet", "network", "connect", "reach"]) {
        "network"
    } else if has(&["sarvam"]) {
        "Sarvam: other"
    } else if has(&["no sound"]) {
        "sound"
    } else {
        "other"
    }
}

/// The name of a key that writes nothing, such as f5 or escape: it can explain why a game closed. A letter could be a part of a word.
fn shortcut(step: &Step) -> String {
    let keys = step.args.get("keys").and_then(|k| k.as_str()).unwrap_or_default();
    match parse_keys(keys) {
        Ok((held, key)) if step.name == "press_key" && !writes(&held, key) => format!(" {}", keys.trim().to_lowercase()),
        _ => String::new(),
    }
}

impl Report {
    fn line(&mut self, words: String) {
        if self.lines.len() == LINES {
            self.lines.pop_front();
        }
        self.lines.push_back(format!("{} {words}", local(rt::now_ms()).format("%H:%M:%S")));
    }

    /// " (look 1200, risk check 300)". The risk check and the first look come before the time of the step itself.
    fn parts(&mut self) -> String {
        let parts: Vec<_> = self.parts.drain(..).map(|(name, ms)| format!("{name} {ms}")).collect();
        if parts.is_empty() { String::new() } else { format!(" ({})", parts.join(", ")) }
    }

    pub fn add(&mut self, event: &Event) {
        match event {
            Event::User(_) => {
                self.parts.clear();
                self.line("a request".into());
            }
            Event::Step(step) if step.state == StepState::Running => self.running = Some((step.name.clone(), Instant::now())),
            Event::Step(step) => {
                let ms = self.running.take().filter(|(name, _)| *name == step.name).map_or(0, |(_, start)| start.elapsed().as_millis());
                let state = match step.state {
                    StepState::Done => "done",
                    StepState::Failed => "FAILED",
                    _ => "refused",
                };
                // The name of a tool comes from Dost. A model can invent one, but then no step runs.
                let parts = self.parts();
                self.line(format!("  {}{} {state} {ms} ms{parts}", step.name, shortcut(step)));
            }
            // They go in the line of their step, so they do not push older lines out of the report.
            Event::Timing((name, ms)) if PARTS.contains(name) => match self.parts.iter_mut().find(|(known, _)| known == name) {
                Some((_, sum)) => *sum += ms,
                None => self.parts.push((*name, *ms)),
            },
            Event::Timing((name, ms)) => self.line(format!("  {name} after {ms} ms")),
            Event::Ask(Some(_)) => self.line("  a question to the user".into()),
            Event::Paused(_) => self.line("  paused by the user".into()),
            Event::Dost(_) => self.line("  an answer".into()),
            Event::Error(message) => self.line(format!("ERROR {}", kind(message))),
            _ => {}
        }
    }

    pub fn text(&self, app: &AppHandle, settings: &Settings) -> String {
        let displays: Vec<_> = app
            .available_monitors()
            .unwrap_or_default()
            .iter()
            .map(|m| format!("{}x{} at {},{} scale {} %", m.size().width, m.size().height, m.position().x, m.position().y, (m.scale_factor() * 100.0).round()))
            .collect();
        let on = json!({
            "language": settings.language, "reasoning": settings.reasoning, "planning": settings.planning, "memory": settings.memory, "pictures": settings.pictures,
            "riskCheck": settings.risk_check, "speechInput": settings.speech_input, "spokenReplies": settings.spoken_replies, "screens": settings.screens,
            "backgroundLookup": settings.background_lookup, "replyReader": settings.reply_reader, "dictation": settings.dictation,
            "mcpGate": settings.mcp_gate, "freefall": settings.freefall,
        });
        format!(
            "Dost {} on {} {}\nDisplays: {}\nSettings: {on}\n\n{}",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            displays.join("; "),
            if self.lines.is_empty() { "Nothing happened since Dost started.".to_owned() } else { self.lines.iter().cloned().collect::<Vec<_>>().join("\n") }
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_has_times_and_kinds_and_never_words() {
        let press = |keys: &str| {
            let args = json!({ "keys": keys }).as_object().unwrap().clone();
            Event::Step(Step { name: "press_key".into(), args, state: StepState::Done, text: None })
        };
        let mut report = Report::default();
        for event in [
            Event::User("mail my secret plan".into()),
            Event::Dost("the secret is sent".into()),
            Event::Ask(Some("Send secret?".into())),
            Event::Error("The key is secret and wrong".into()),
            Event::Error("Another program uses the microphone: secret".into()),
            Event::Timing(("first action", 900)),
            Event::Timing(("look", 1200)),
            Event::Timing(("driver action", 300)),
            Event::Timing(("look", 800)),
            press("ctrl+w"),
            press("q"),
        ] {
            report.add(&event);
        }
        let all = report.lines.iter().cloned().collect::<Vec<_>>().join("\n");
        assert!(!all.contains("secret"), "{all}");
        assert!(all.contains("Sarvam: the key") && all.contains("microphone: busy or broken") && all.contains("first action after 900 ms"), "{all}");
        assert!(all.contains("press_key ctrl+w done 0 ms (look 2000, driver action 300)") && !all.contains("press_key q"), "{all}");
        assert!(all.ends_with("press_key done 0 ms"), "the times belong to one step: {all}");
        (0..200).for_each(|_| report.add(&Event::User(String::new())));
        assert_eq!(report.lines.len(), LINES);
    }
}
