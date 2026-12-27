//! The functions of Native.kt. A session is a number, so Kotlin can never hold a pointer to something that is gone.
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use dost_desktop::store::Vault;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JByteArray, JClass, JValue},
    sys::{jbyteArray, jlong},
};

use crate::bridge::{Bridge, Safe};

static OPEN: LazyLock<Mutex<HashMap<jlong, Arc<Bridge>>>> = LazyLock::new(Mutex::default);

fn with<T>(work: impl FnOnce(&mut HashMap<jlong, Arc<Bridge>>) -> T) -> T {
    work(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner))
}

fn find(session: jlong) -> Option<Arc<Bridge>> {
    with(|open| open.get(&session).cloned())
}

/// Vault.kt. Its key never leaves the keystore of the phone.
struct Keystore {
    vm: JavaVM,
    class: GlobalRef,
}

impl Keystore {
    /// Only a thread of Java can find a class of the app, so this runs in `open`.
    fn new(env: &mut JNIEnv) -> jni::errors::Result<Self> {
        let class = env.find_class("in/dost/mobile/Vault")?;
        Ok(Self { vm: env.get_java_vm()?, class: env.new_global_ref(class)? })
    }

    /// Null from Kotlin is None. So is a problem of Java, which must not stay in the thread.
    fn call(&self, name: &str, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut env = self.vm.attach_current_thread().ok()?;
        let given = env.byte_array_from_slice(bytes).ok()?;
        let answer = env.call_static_method(&self.class, name, "([B)[B", &[JValue::Object(&given)]).and_then(|answer| answer.l());
        if env.exception_check().unwrap_or(false) {
            let _ = env.exception_clear();
            return None;
        }
        let answer = answer.ok().filter(|answer| !answer.is_null())?;
        env.convert_byte_array(JByteArray::from(answer)).ok()
    }
}

impl Vault for Keystore {
    fn lock(&self, text: &str) -> Option<Vec<u8>> {
        self.call("lock", text.as_bytes())
    }

    fn open(&self, bytes: &[u8]) -> Option<String> {
        String::from_utf8(self.call("open", bytes)?).ok()
    }
}

fn give(env: &JNIEnv, bytes: Option<Vec<u8>>) -> jbyteArray {
    bytes.and_then(|b| env.byte_array_from_slice(&b).ok()).map_or(std::ptr::null_mut(), JByteArray::into_raw)
}

#[unsafe(no_mangle)]
extern "system" fn Java_in_dost_mobile_Native_open(mut env: JNIEnv, _: JClass, config: JByteArray) -> jlong {
    let Ok(safe) = Keystore::new(&mut env) else { return 0 };
    let safe: Safe = Arc::new(safe);
    let Some(bridge) = env.convert_byte_array(&config).ok().and_then(|c| Bridge::open(&c, Some(safe))) else { return 0 };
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
