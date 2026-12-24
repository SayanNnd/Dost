//! The functions of Native.kt. A session is a number, so Kotlin can never hold a pointer to something that is gone.
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use jni::{
    JNIEnv,
    objects::{JByteArray, JClass},
    sys::{jbyteArray, jlong},
};

use crate::bridge::{Bridge, tables};

static OPEN: LazyLock<Mutex<HashMap<jlong, Arc<Bridge>>>> = LazyLock::new(Mutex::default);

fn with<T>(work: impl FnOnce(&mut HashMap<jlong, Arc<Bridge>>) -> T) -> T {
    work(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner))
}

fn find(session: jlong) -> Option<Arc<Bridge>> {
    with(|open| open.get(&session).cloned())
}

fn give(env: &JNIEnv, bytes: Option<Vec<u8>>) -> jbyteArray {
    bytes.and_then(|b| env.byte_array_from_slice(&b).ok()).map_or(std::ptr::null_mut(), JByteArray::into_raw)
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_open(env: JNIEnv, _: JClass, config: JByteArray) -> jlong {
    let Some(bridge) = env.convert_byte_array(&config).ok().and_then(|c| Bridge::open(&c)) else { return 0 };
    with(|open| {
        let session = open.keys().max().unwrap_or(&0) + 1;
        open.insert(session, Arc::new(bridge));
        session
    })
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_next(env: JNIEnv, _: JClass, session: jlong) -> jbyteArray {
    let next = find(session).and_then(|bridge| bridge.next());
    if next.is_none() {
        with(|open| open.remove(&session));
    }
    give(&env, next)
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_send(env: JNIEnv, _: JClass, session: jlong, message: JByteArray) {
    if let (Some(bridge), Ok(message)) = (find(session), env.convert_byte_array(&message)) {
        bridge.send(&message);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_audio(env: JNIEnv, _: JClass, session: jlong, pcm: JByteArray) {
    if let (Some(bridge), Ok(pcm)) = (find(session), env.convert_byte_array(&pcm)) {
        bridge.audio(pcm);
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_close(_: JNIEnv, _: JClass, session: jlong) {
    if let Some(bridge) = find(session) {
        bridge.close();
    }
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_tables(env: JNIEnv, _: JClass) -> jbyteArray {
    give(&env, serde_json::to_vec(&tables()).ok())
}
