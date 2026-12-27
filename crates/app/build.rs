const COMMANDS: &[&str] = &[
    "connect",
    "talk",
    "audio",
    "mic_failed",
    "submit",
    "press",
    "secret",
    "remove_later",
    "change_list",
    "dictation_done",
    "read_bill",
    "save_reminder",
    "open_source",
    "open_settings",
    "hide",
    "size",
    "glow",
    "typing",
    "settings",
    "save_settings",
    "memory",
    "connections",
    "voice",
    "sample",
    "home",
    "report",
    "reply_reader",
    "chat",
    "chat_stop",
    "do_task",
    "meeting",
    "meeting_sound",
    "meeting_file",
    "meeting_watch",
    "meeting_notes",
    "test_result",
];

fn main() {
    // Without this list every page could call every command.
    let app = tauri_build::AppManifest::new().commands(COMMANDS);
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(app)).expect("tauri.conf.json is valid");
}
