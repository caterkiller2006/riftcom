//! Passerelle avec la partie Android, écrite en Kotlin (classe `org.riftcom.client.Moteur`).
//! Une seule connexion à la fois ; aucune erreur ne remonte sous forme de plantage.

use std::sync::{Arc, Mutex};

use jni::objects::{JByteArray, JClass, JShortArray, JString};
use jni::sys::{jboolean, jint, jstring};
use std::path::Path;
use jni::JNIEnv;
use serde_json::json;

use crate::{images, lock, pads, set_own_avatar, Failure, Phone};

static PHONE: Mutex<Option<Arc<Phone>>> = Mutex::new(None);

/// Copie de la connexion : le verrou n'est jamais gardé pendant un appel au moteur.
fn phone() -> Option<Arc<Phone>> {
    lock(&PHONE).clone()
}

fn text(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|s| s.into()).unwrap_or_default()
}

fn give(env: &JNIEnv, s: String) -> jstring {
    env.new_string(s).map(|s| s.into_raw()).unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_connecter(
    mut env: JNIEnv, _: JClass, dir: JString, server: JString, nick: JString, password: JString, accepted: JString, typed: JString,
) -> jstring {
    let [dir, server, nick, password, accepted, typed] = [dir, server, nick, password, accepted, typed].map(|s| text(&mut env, &s));
    let old = lock(&PHONE).take();
    drop(old);
    let answer = match Phone::connect(dir.into(), &server, &nick, &password, &accepted, &typed) {
        Ok(p) => {
            *lock(&PHONE) = Some(Arc::new(p));
            json!({"result": "ok"})
        }
        Err(Failure::Unknown(fp)) => json!({"result": "unknown", "fingerprint": fp}),
        Err(Failure::Changed { expected, got }) => json!({"result": "changed", "expected": expected, "fingerprint": got}),
        Err(Failure::Password) => json!({"result": "password"}),
        Err(Failure::Other(m)) => json!({"result": "error", "message": m}),
    };
    give(&env, answer.to_string())
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_quitter(_: JNIEnv, _: JClass) {
    let old = lock(&PHONE).take();
    drop(old);
}

/// État à afficher, en JSON ; chaîne vide si l'on n'est pas connecté.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_etat(env: JNIEnv, _: JClass) -> jstring {
    give(&env, phone().map(|p| p.state().to_string()).unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_micro(env: JNIEnv, _: JClass, pcm: JShortArray, n: jint) {
    let Some(p) = phone() else { return };
    let len = env.get_array_length(&pcm).unwrap_or(0).min(n).max(0);
    let mut buf = vec![0i16; len as usize];
    if env.get_short_array_region(&pcm, 0, &mut buf).is_ok() {
        p.mic(&buf);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_lire(env: JNIEnv, _: JClass, pcm: JShortArray) {
    let mut buf = vec![0i16; env.get_array_length(&pcm).unwrap_or(0).max(0) as usize];
    if let Some(p) = phone() {
        p.fill(&mut buf);
    }
    let _ = env.set_short_array_region(&pcm, 0, &buf);
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_salon(mut env: JNIEnv, _: JClass, id: jint, password: JString) {
    let password = text(&mut env, &password);
    if let Some(p) = phone() {
        p.join(id as u32, &password);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_reseauChange(_: JNIEnv, _: JClass) {
    if let Some(p) = phone() {
        p.network_changed();
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_volume(_: JNIEnv, _: JClass, id: jint, percent: jint) {
    if let Some(p) = phone() {
        p.set_volume(id as u32, percent.clamp(0, 200) as u32);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_couperPersonne(_: JNIEnv, _: JClass, id: jint, on: jboolean) {
    if let Some(p) = phone() {
        p.mute_user(id as u32, on != 0);
    }
}

/// Chaîne vide : envoyé ; sinon la raison du refus.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_ecrire(mut env: JNIEnv, _: JClass, place: JString, message: JString) -> jstring {
    let (place, message) = (text(&mut env, &place), text(&mut env, &message));
    let answer = phone().map_or(Err("Tu n'es plus connecté.".into()), |p| p.write(&place, &message));
    give(&env, answer.err().unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_messages(mut env: JNIEnv, _: JClass, place: JString) -> jstring {
    let place = text(&mut env, &place);
    give(&env, phone().map_or("[]".into(), |p| p.lines(&place).to_string()))
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_regarder(mut env: JNIEnv, _: JClass, place: JString) {
    let place = text(&mut env, &place);
    if let Some(p) = phone() {
        p.look(&place);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_oublier(mut env: JNIEnv, _: JClass, place: JString) {
    let place = text(&mut env, &place);
    if let Some(p) = phone() {
        p.forget(&place);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_accueilVu(_: JNIEnv, _: JClass) {
    if let Some(p) = phone() {
        p.popup_seen();
    }
}

/// Image déjà reçue (« data: »), même hors connexion ; vide si elle manque.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_image(mut env: JNIEnv, _: JClass, dir: JString, hash: JString) -> jstring {
    let (dir, hash) = (text(&mut env, &dir), text(&mut env, &hash));
    give(&env, images::cached(dir.as_ref(), &hash))
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_monAvatar(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = text(&mut env, &dir);
    give(&env, images::own(dir.as_ref()))
}

/// Tableau vide : retire l'avatar. Renvoie la raison d'un refus, vide si c'est fait.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_changerAvatar(mut env: JNIEnv, _: JClass, dir: JString, data: JByteArray) -> jstring {
    let dir = text(&mut env, &dir);
    let answer = env
        .convert_byte_array(&data)
        .map_err(|e| e.to_string())
        .and_then(|d| set_own_avatar(dir.as_ref(), &d, phone().as_deref()));
    give(&env, answer.err().unwrap_or_default())
}

/// Tableau JSON de `p:…`, `c:…` et `r:…`.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_destinataires(mut env: JNIEnv, _: JClass, keys: JString) {
    let keys: Vec<String> = serde_json::from_str(&text(&mut env, &keys)).unwrap_or_default();
    if let Some(p) = phone() {
        p.whisper_to(&keys);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_fermerChuchotement(_: JNIEnv, _: JClass) {
    if let Some(p) = phone() {
        p.whisper_close();
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_chuchoter(_: JNIEnv, _: JClass, slot: jint) {
    if let Some(p) = phone() {
        p.whisper(slot.clamp(0, 8) as u8);
    }
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_sons(mut env: JNIEnv, _: JClass, dir: JString) -> jstring {
    let dir = text(&mut env, &dir);
    give(&env, pads::load(dir.as_ref()).to_string())
}

/// Chaîne vide : enregistré ; sinon la raison.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_garderSons(mut env: JNIEnv, _: JClass, dir: JString, json: JString) -> jstring {
    let (dir, json) = (text(&mut env, &dir), text(&mut env, &json));
    give(&env, pads::save(dir.as_ref(), &json).err().unwrap_or_default())
}

/// `pcm` : fichier décodé par Android (16 bits mono à `rate`). Renvoie `{sound, seconds}` ou `{error}`.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_ajouterSon(mut env: JNIEnv, _: JClass, dir: JString, pcm: JString, rate: jint) -> jstring {
    let (dir, pcm) = (text(&mut env, &dir), text(&mut env, &pcm));
    let added = std::fs::read(pcm).map_err(|e| e.to_string()).and_then(|d| pads::add(Path::new(&dir), &d, rate.max(0) as u32));
    give(&env, match added {
        Ok((sound, seconds)) => json!({"sound": sound, "seconds": seconds}),
        Err(e) => json!({"error": e}),
    }.to_string())
}

/// Chaîne vide : le son est parti ; sinon la raison du refus.
#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_jouerSon(env: JNIEnv, _: JClass, id: jint, solo: jboolean) -> jstring {
    let answer = phone().map_or(Err("Tu n'es plus connecté.".into()), |p| p.play_pad(id as u64, solo != 0));
    give(&env, answer.err().unwrap_or_default())
}

#[no_mangle]
pub extern "system" fn Java_org_riftcom_client_Moteur_arreterSon(_: JNIEnv, _: JClass) {
    if let Some(p) = phone() {
        p.stop_pad();
    }
}

macro_rules! switch {
    ($($name:ident => $call:ident),* $(,)?) => {$(
        #[no_mangle]
        pub extern "system" fn $name(_: JNIEnv, _: JClass, on: jboolean) {
            if let Some(p) = phone() {
                p.$call(on != 0);
            }
        }
    )*};
}
switch! {
    Java_org_riftcom_client_Moteur_couperMicro => set_muted,
    Java_org_riftcom_client_Moteur_couperCasque => set_deafened,
    Java_org_riftcom_client_Moteur_modeMaintenir => set_ptt,
    Java_org_riftcom_client_Moteur_maintenir => hold,
    Java_org_riftcom_client_Moteur_reductionBruit => set_noise,
}
