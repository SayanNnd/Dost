//! Messages from the windows. build.rs and capabilities/ say which window may send which.
use dost_core::sarvam::chat::Line;
use serde_json::{Value, json};
use tauri::{
    AppHandle, State, Wry,
    ipc::{Channel, Invoke, InvokeBody, InvokeResponseBody, Request, Response},
};
use tokio::sync::oneshot;

use crate::{
    dost::{Ask, Mail},
    testing, windows,
};

pub fn handler() -> impl Fn(Invoke<Wry>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        connect,
        talk,
        audio,
        mic_failed,
        submit,
        press,
        secret,
        remove_later,
        change_list,
        dictation_done,
        read_bill,
        bill_values,
        compare_bills,
        read_recording,
        save_reminder,
        open_source,
        open_settings,
        hide,
        size,
        glow,
        typing,
        settings,
        save_settings,
        memory,
        connections,
        voice,
        sample,
        family,
        family_sound,
        home,
        report,
        reply_reader,
        chat,
        chat_stop,
        do_task,
        meeting,
        meeting_sound,
        meeting_file,
        meeting_watch,
        meeting_notes,
        post,
        post_file,
        post_media,
        post_watch,
        job,
        job_watch,
        sync,
        sync_watch,
        test_result
    ]
}

#[tauri::command]
fn connect(mail: State<Mail>, channel: Channel<InvokeResponseBody>) {
    mail.send(Ask::Connect(channel));
}

#[tauri::command]
fn talk(mail: State<Mail>) {
    mail.send(Ask::Talk);
}

#[tauri::command]
fn audio(mail: State<Mail>, request: Request) {
    if let InvokeBody::Raw(pcm) = request.body() {
        mail.send(Ask::Audio(pcm.clone()));
    }
}

#[tauri::command]
fn mic_failed(mail: State<Mail>, value: String) {
    mail.send(Ask::MicFailed(value));
}

#[tauri::command]
fn submit(mail: State<Mail>, value: String) {
    mail.send(Ask::Submit(value));
}

#[tauri::command]
fn press(mail: State<Mail>, value: String) {
    mail.send(Ask::Press(value));
}

/// A private value for one field. It goes to the driver and nowhere else.
#[tauri::command]
fn secret(mail: State<Mail>, value: Option<String>) {
    mail.send(Ask::Secret(value));
}

#[tauri::command]
fn remove_later(mail: State<Mail>, value: String) {
    mail.send(Ask::RemoveLater(value));
}

/// A button in the list of tasks that wait for their turn.
#[tauri::command]
fn change_list(mail: State<Mail>, value: Value) {
    mail.send(Ask::ChangeList(value));
}

#[tauri::command]
fn dictation_done(mail: State<Mail>) {
    mail.send(Ask::DictationDone);
}

/// A bill or another paper that the user chose. It comes as bytes, goes to Sarvam and is not kept.
#[tauri::command]
async fn read_bill(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(file) = request.body() else { return Err("Dost did not get the file.".into()) };
    let file = file.clone();
    answer(mail, |reply| Ask::ReadBill(file, reply)).await?
}

/// The same, but only its values. The user compares two bills.
#[tauri::command]
async fn bill_values(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(file) = request.body() else { return Err("Dost did not get the file.".into()) };
    let file = file.clone();
    answer(mail, |reply| Ask::BillValues(file, reply)).await?
}

#[tauri::command]
async fn compare_bills(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::CompareBills(value, reply)).await?
}

/// A recording that the user chose. It comes as bytes, goes to Sarvam and is not kept.
#[tauri::command]
async fn read_recording(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(file) = request.body() else { return Err("Dost did not get the recording.".into()) };
    let file = file.clone();
    answer(mail, |reply| Ask::ReadRecording(file, reply)).await?
}

#[tauri::command]
async fn save_reminder(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::SaveReminder(value, reply)).await?
}

/// The user wants to see where an answer came from.
#[tauri::command]
fn open_source(mail: State<Mail>, value: String) {
    mail.send(Ask::OpenSource(value));
}

#[tauri::command]
fn hide(mail: State<Mail>) {
    mail.send(Ask::Hide);
}

// Windows can hang when a command makes a window on the main thread. An async command runs on another one.
#[tauri::command]
async fn open_settings(app: AppHandle) {
    windows::open_app(&app, "settings");
}

#[tauri::command]
fn size(app: AppHandle, value: (f64, f64)) {
    windows::place_overlay(&app, value);
}

/// The light on the top edge of the screen. Async, because the first call makes a window.
#[tauri::command]
async fn glow(app: AppHandle, value: bool) {
    windows::glow(&app, value);
}

/// The floating window can take the cursor only while the user types a request in it.
#[tauri::command]
fn typing(app: AppHandle, value: bool) {
    windows::let_type(&app, value);
}

async fn answer<T>(mail: State<'_, Mail>, ask: impl FnOnce(oneshot::Sender<T>) -> Ask) -> Result<T, String> {
    let (reply, answer) = oneshot::channel();
    mail.send(ask(reply));
    answer.await.map_err(|_| "Dost is closing.".into())
}

#[tauri::command]
async fn settings(mail: State<'_, Mail>) -> Result<Value, String> {
    answer(mail, Ask::Settings).await
}

#[tauri::command]
async fn save_settings(mail: State<'_, Mail>, value: Value) -> Result<(), String> {
    answer(mail, |reply| Ask::Save(value, reply)).await?
}

/// Null shows the connections. The answer never has a token.
#[tauri::command]
async fn connections(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Connections(value, reply)).await?
}

/// Null reads the list of what Dost remembers.
#[tauri::command]
async fn memory(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Memory(value, reply)).await?
}

/// The voice that these choices give, before the user saves them.
#[tauri::command]
async fn voice(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Voice(value, reply)).await
}

#[tauri::command]
async fn sample(mail: State<'_, Mail>, value: Value) -> Result<Response, String> {
    answer(mail, |reply| Ask::Sample(value, reply)).await?.map(Response::new)
}

/// The voice of a family member.
#[tauri::command]
async fn family(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Family(value, reply)).await?
}

/// The recording of the sentence, straight from the microphone.
#[tauri::command]
async fn family_sound(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(sound) = request.body() else { return Err("Dost did not get the recording.".into()) };
    let sound = sound.clone();
    answer(mail, |reply| Ask::FamilySound(sound, reply)).await?
}

/// The numbers and the saved tasks for the first page of the app window.
#[tauri::command]
async fn home(mail: State<'_, Mail>) -> Result<Value, String> {
    answer(mail, Ask::Home).await?
}

/// The report about problems, without words of the user.
#[tauri::command]
async fn report(mail: State<'_, Mail>) -> Result<String, String> {
    answer(mail, Ask::Report).await
}

/// Does this model for a yes or a no run on this computer?
#[tauri::command]
async fn reply_reader(mail: State<'_, Mail>, value: String) -> Result<Value, String> {
    answer(mail, |reply| Ask::ReplyReader(value, reply)).await
}

/// A conversation in the app window. The words of the answer go through the channel while they arrive.
#[tauri::command]
async fn chat(mail: State<'_, Mail>, value: Vec<Line>, channel: Channel<String>) -> Result<(), String> {
    answer(mail, |reply| Ask::Chat(value, channel, reply)).await?
}

/// The buttons for a meeting, and the news from the recorder in the floating window.
#[tauri::command]
async fn meeting(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Meeting(value, reply)).await?
}

#[tauri::command]
fn meeting_sound(mail: State<Mail>, request: Request) {
    if let InvokeBody::Raw(piece) = request.body() {
        mail.send(Ask::MeetingSound(piece.clone()));
    }
}

/// A recording that the user chose.
#[tauri::command]
async fn meeting_file(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(file) = request.body() else { return Err("Choose a file.".into()) };
    let file = file.clone();
    answer(mail, |reply| Ask::MeetingFile(file, reply)).await?
}

#[tauri::command]
fn meeting_watch(mail: State<Mail>, channel: Channel<Value>) {
    mail.send(Ask::MeetingWatch(channel));
}

#[tauri::command]
async fn meeting_notes(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::MeetingNotes(value, reply)).await?
}

/// The LinkedIn draft: a change, a look at the final post, or the yes to it.
#[tauri::command]
async fn post(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Post(value, reply)).await?
}

/// A picture or a video that the user chose for the draft. Its name is in the header, because the body has the bytes.
#[tauri::command]
async fn post_file(mail: State<'_, Mail>, request: Request<'_>) -> Result<Value, String> {
    let InvokeBody::Raw(file) = request.body() else { return Err("Choose a file.".into()) };
    let coded = request.headers().get("x-name").and_then(|name| name.to_str().ok()).unwrap_or_default();
    let name = url::form_urlencoded::parse(format!("n={coded}").as_bytes()).next().map(|(_, name)| name.into_owned()).unwrap_or_default();
    let file = file.clone();
    answer(mail, |reply| Ask::PostFile(name, file, reply)).await?
}

#[tauri::command]
async fn post_media(mail: State<'_, Mail>) -> Result<Response, String> {
    answer(mail, Ask::PostMedia).await?.map(Response::new)
}

#[tauri::command]
fn post_watch(mail: State<Mail>, channel: Channel<Value>) {
    mail.send(Ask::PostWatch(channel));
}

/// A job in the background: a new one, or a button of one. The floating window opens a finished PDF with it.
#[tauri::command]
async fn job(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Job(value, reply)).await?
}

#[tauri::command]
fn job_watch(mail: State<Mail>, channel: Channel<Value>) {
    mail.send(Ask::JobWatch(channel));
}

/// The other devices of the user: a chat for them, a code for a new one, or the end of a link.
#[tauri::command]
async fn sync(mail: State<'_, Mail>, value: Value) -> Result<Value, String> {
    answer(mail, |reply| Ask::Sync(value, reply)).await?
}

#[tauri::command]
fn sync_watch(mail: State<Mail>, channel: Channel<Value>) {
    mail.send(Ask::SyncWatch(channel));
}

#[tauri::command]
fn chat_stop(mail: State<Mail>) {
    mail.send(Ask::ChatStop);
}

/// A task from the app window. The window goes away first: Dost works in the window in front, and that must not be its own.
#[tauri::command]
async fn do_task(app: AppHandle, mail: State<'_, Mail>, value: String) -> Result<(), String> {
    windows::step_aside(&app);
    tokio::time::sleep(std::time::Duration::from_millis(400)).await;
    mail.send(Ask::Submit(value));
    Ok(())
}

#[tauri::command]
fn test_result(id: u64, ok: bool, value: Value) {
    testing::answer(&json!({ "id": id, "ok": ok, (if ok { "result" } else { "error" }): value }));
}
