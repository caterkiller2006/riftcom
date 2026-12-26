//! API REST de Riftcom (HTTPS), au-dessus du protocole d'administration.
//!
//! Le service se connecte au serveur Riftcom comme un client ordinaire, avec son identité et un rôle (par défaut `api`).
//! Il n'a donc **aucun pouvoir propre** : chaque action est revérifiée par le serveur selon les droits de ce rôle, et un refus
//! revient à l'appelant avec le message du serveur.

pub mod host;
pub mod keys;
pub mod tls;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{DefaultBodyLimit, Path, Query, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use riftcom_client::session::Session;
use riftcom_client::state::{Event, ServerState};
use riftcom_protocol::{PasswordChange, NO_PARENT};
use serde::Deserialize;
use serde_json::{json, Value};

/// Débit par défaut d'un salon créé sans précision (même valeur que le serveur).
const DEFAULT_BITRATE: u16 = 64;

// ------------------------------------------------------------------ erreurs

#[derive(Debug)]
pub struct ApiError(pub StatusCode, pub String);

impl ApiError {
    fn bad(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::BAD_REQUEST, msg.into())
    }
    fn not_found(msg: impl Into<String>) -> Self {
        ApiError(StatusCode::NOT_FOUND, msg.into())
    }
    /// Refus du serveur : 403 pour un manque de droits, 422 pour le reste (valeur refusée…).
    fn refused(text: String) -> Self {
        let low = text.to_lowercase();
        let status = if low.contains("permission") || low.contains("droit") || low.contains("inférieur") || low.contains("supérieur") { StatusCode::FORBIDDEN } else { StatusCode::UNPROCESSABLE_ENTITY };
        ApiError(status, text)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.0, Json(json!({ "error": self.1 }))).into_response()
    }
}

type Res = Result<Json<Value>, ApiError>;

// ------------------------------------------------------------------ passerelle vers le serveur

pub struct Gateway {
    session: Session,
    /// Une seule commande à la fois : on attend sa conséquence (ou le refus du serveur) avant la suivante.
    busy: Mutex<()>,
}

impl Gateway {
    pub fn new(session: Session) -> Gateway {
        Gateway { session, busy: Mutex::new(()) }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    pub fn snapshot(&self) -> ServerState {
        self.session.snapshot()
    }

    pub fn is_lost(&self) -> bool {
        self.session.is_lost()
    }

    /// Envoie une commande puis attend qu'`done` reconnaisse son effet (sur l'état ou sur un événement).
    /// Une notice du serveur pendant l'attente est un refus.
    pub fn exec<T>(&self, timeout: Duration, send: impl FnOnce(&Session), mut done: impl FnMut(Option<&Event>, &ServerState) -> Option<T>) -> Result<T, ApiError> {
        let _one_at_a_time = self.busy.lock().unwrap_or_else(|e| e.into_inner());
        if self.session.is_lost() {
            return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, "connexion au serveur Riftcom perdue".into()));
        }
        while self.session.next_event(Duration::ZERO).is_some() {} // on ne garde rien d'avant la commande
        send(&self.session);
        let end = Instant::now() + timeout;
        // Le serveur répond aussi par des notices en cas de succès (« 1 personne déplacée… ») : une notice n'est un refus que si l'effet
        // attendu n'apparaît pas dans la foulée.
        let mut refusal: Option<(Instant, String)> = None;
        loop {
            let ev = self.session.next_event(Duration::from_millis(40));
            if let Some(Event::Notice(t)) = &ev {
                refusal.get_or_insert_with(|| (Instant::now(), t.clone()));
            }
            if let Some(Event::Kicked { reason, .. }) = &ev {
                return Err(ApiError(StatusCode::SERVICE_UNAVAILABLE, format!("le service API a été exclu du serveur ({reason})")));
            }
            if let Some(v) = done(ev.as_ref(), &self.session.snapshot()) {
                return Ok(v);
            }
            if let Some((at, text)) = &refusal {
                if at.elapsed() >= Duration::from_millis(500) {
                    return Err(ApiError::refused(text.clone()));
                }
            }
            if Instant::now() >= end {
                return Err(ApiError(StatusCode::GATEWAY_TIMEOUT, "le serveur n'a pas confirmé l'opération à temps (droits insuffisants ?)".into()));
            }
        }
    }
}

// ------------------------------------------------------------------ état partagé et authentification

/// Connexion au serveur de chaque clé d'API : (nom de la clé → passerelle, ou la raison pour laquelle elle est indisponible).
/// Chaque clé a sa propre identité sur le serveur (son nom pour pseudo, son rôle pour droits) : les journaux du serveur disent qui fait quoi.
pub type Gateways = std::collections::HashMap<String, Result<Arc<Gateway>, String>>;

#[derive(Clone)]
pub struct AppState {
    pub gateways: Arc<Gateways>,
    pub keys: Arc<keys::KeyStore>,
}

impl AppState {
    /// Toutes les clés partagent la même connexion (service autonome).
    pub fn shared(gw: Arc<Gateway>, keys: keys::KeyStore) -> AppState {
        let gateways = keys.names().into_iter().map(|n| (n.to_string(), Ok(gw.clone()))).collect();
        AppState { gateways: Arc::new(gateways), keys: Arc::new(keys) }
    }
}

/// Qui appelle : la passerelle de la clé présentée (placée par `auth`).
#[derive(Clone)]
pub struct Caller {
    pub gw: Arc<Gateway>,
}

#[axum::async_trait]
impl<S: Send + Sync> axum::extract::FromRequestParts<S> for Caller {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut axum::http::request::Parts, _: &S) -> Result<Self, ApiError> {
        parts.extensions.get::<Caller>().cloned().ok_or_else(|| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "appelant inconnu".into()))
    }
}

/// Journal d'audit : qui (nom de la clé), quoi, résultat. Jamais le corps de la requête (il peut contenir un mot de passe de salon).
fn audit(who: &str, method: &str, path: &str, status: u16) {
    // Dans le journal du serveur (celui de la fenêtre et du fichier dans l'application, la sortie d'erreur sinon).
    riftcom_server::log_line(&format!("API « {who} » {method} {path} -> {status}"));
}

async fn auth(State(st): State<AppState>, mut req: Request, next: Next) -> Response {
    let presented = req.headers().get(header::AUTHORIZATION).and_then(|v| v.to_str().ok()).and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("").to_string();
    let method = req.method().to_string();
    let path = req.uri().path().to_string();
    match st.keys.verify(&presented) {
        Some(name) => {
            let name = name.to_string();
            match st.gateways.get(&name) {
                Some(Ok(gw)) => {
                    req.extensions_mut().insert(Caller { gw: gw.clone() });
                }
                other => {
                    let why = match other {
                        Some(Err(e)) => e.clone(),
                        _ => "connexion de cette clé au serveur indisponible".into(),
                    };
                    audit(&name, &method, &path, 503);
                    return (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": why }))).into_response();
                }
            }
            let resp = next.run(req).await;
            audit(&name, &method, &path, resp.status().as_u16());
            resp
        }
        None => {
            tokio::time::sleep(Duration::from_millis(300)).await; // freine les essais en rafale
            audit("(clé refusée)", &method, &path, 401);
            (StatusCode::UNAUTHORIZED, [(header::WWW_AUTHENTICATE, "Bearer")], Json(json!({ "error": "clé d'API absente ou invalide (en-tête « Authorization: Bearer RFA-… »)" }))).into_response()
        }
    }
}

// ------------------------------------------------------------------ vues JSON

fn uid_hex(uid: u64) -> String {
    format!("{uid:016x}")
}

fn channel_json(st: &ServerState, c: &riftcom_protocol::ChannelInfo) -> Value {
    json!({
        "id": c.id,
        "parent": (c.parent != NO_PARENT).then_some(c.parent),
        "name": c.name,
        "max_users": c.max_users,
        "bitrate_kbps": c.bitrate_kbps,
        "has_password": c.has_password,
        "restricted": c.restricted,
        "position": c.position,
        "is_default": c.is_default,
        "groups": st.channel_access.get(&c.id).cloned(),
        "users": st.users.values().filter(|u| u.channel == c.id).map(|u| u.session).collect::<Vec<_>>(),
    })
}

fn user_json(u: &riftcom_protocol::UserInfo) -> Value {
    json!({ "session": u.session, "uid": uid_hex(u.uid), "nick": u.nick, "channel": u.channel, "muted": u.muted, "deafened": u.deafened, "roles": u.groups })
}

fn role_json(st: &ServerState, g: &riftcom_protocol::GroupInfo) -> Value {
    json!({ "name": g.name, "display": g.display, "color": g.color, "priority": g.priority, "permissions": st.group_perms.get(&g.name).cloned() })
}

fn sorted(v: &[String]) -> Vec<String> {
    let mut v = v.to_vec();
    v.sort();
    v.dedup();
    v
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, ApiError> + Send + 'static) -> Result<T, ApiError> {
    tokio::task::spawn_blocking(f).await.map_err(|_| ApiError(StatusCode::INTERNAL_SERVER_ERROR, "erreur interne".into()))?
}

fn field_str(b: &Value, name: &str) -> Result<Option<String>, ApiError> {
    match b.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(ApiError::bad(format!("« {name} » doit être un texte"))),
    }
}

fn field_u16(b: &Value, name: &str) -> Result<Option<u16>, ApiError> {
    match b.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v.as_u64().and_then(|n| u16::try_from(n).ok()).map(Some).ok_or_else(|| ApiError::bad(format!("« {name} » doit être un entier entre 0 et 65535"))),
    }
}

fn field_list(b: &Value, name: &str) -> Result<Option<Vec<String>>, ApiError> {
    match b.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) => a.iter().map(|x| x.as_str().map(String::from).ok_or_else(|| ApiError::bad(format!("« {name} » doit être une liste de textes")))).collect::<Result<Vec<_>, _>>().map(Some),
        Some(_) => Err(ApiError::bad(format!("« {name} » doit être une liste de textes"))),
    }
}

fn as_object(b: &Value) -> Result<(), ApiError> {
    if b.is_object() { Ok(()) } else { Err(ApiError::bad("le corps doit être un objet JSON")) }
}

/// Un utilisateur se désigne par son numéro de session, ou par son identifiant stable (16 caractères hexadécimaux).
fn resolve_user(st: &ServerState, id: &str) -> Result<u32, ApiError> {
    if id.len() == 16 {
        if let Ok(uid) = u64::from_str_radix(id, 16) {
            return st.session_of_uid(uid).ok_or_else(|| ApiError::not_found(format!("aucun utilisateur connecté avec l'identifiant {id}")));
        }
    }
    let n: u32 = id.parse().map_err(|_| ApiError::bad("utilisateur : numéro de session ou identifiant hexadécimal de 16 caractères attendu"))?;
    if st.users.contains_key(&n) { Ok(n) } else { Err(ApiError::not_found(format!("aucun utilisateur de session {n}"))) }
}

const T: Duration = Duration::from_secs(6);

// ------------------------------------------------------------------ lecture

async fn me(s: Caller) -> Res {
    let st = s.gw.snapshot();
    Ok(Json(json!({
        "session": st.me, "roles": st.my_groups, "permissions": st.my_permissions,
        "server_version": st.server_version, "connected": !s.gw.is_lost(),
    })))
}

async fn list_channels(s: Caller) -> Res {
    let st = s.gw.snapshot();
    Ok(Json(json!({ "channels": st.channels.values().map(|c| channel_json(&st, c)).collect::<Vec<_>>() })))
}

async fn get_channel(s: Caller, Path(id): Path<u32>) -> Res {
    let st = s.gw.snapshot();
    st.channels.get(&id).map(|c| Json(channel_json(&st, c))).ok_or_else(|| ApiError::not_found(format!("salon {id} introuvable")))
}

async fn list_users(s: Caller) -> Res {
    let st = s.gw.snapshot();
    Ok(Json(json!({ "users": st.users.values().map(user_json).collect::<Vec<_>>() })))
}

async fn list_roles(s: Caller) -> Res {
    let st = s.gw.snapshot();
    let mut roles: Vec<_> = st.groups.values().collect();
    roles.sort_by_key(|g| std::cmp::Reverse(g.priority));
    Ok(Json(json!({ "roles": roles.into_iter().map(|g| role_json(&st, g)).collect::<Vec<_>>() })))
}

// ------------------------------------------------------------------ salons

async fn create_channel(s: Caller, Json(b): Json<Value>) -> Result<(StatusCode, Json<Value>), ApiError> {
    as_object(&b)?;
    let name = field_str(&b, "name")?.ok_or_else(|| ApiError::bad("« name » est obligatoire"))?;
    let parent = match b.get("parent") {
        None | Some(Value::Null) => NO_PARENT,
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| ApiError::bad("« parent » doit être un numéro de salon (ou null)"))?,
    };
    let max_users = field_u16(&b, "max_users")?.unwrap_or(0);
    let bitrate = field_u16(&b, "bitrate_kbps")?.unwrap_or(DEFAULT_BITRATE);
    let password = field_str(&b, "password")?;
    let groups = field_list(&b, "groups")?.unwrap_or_default();
    let gw = s.gw.clone();
    let st = gw.snapshot();
    if parent != NO_PARENT && !st.channels.contains_key(&parent) {
        return Err(ApiError::not_found(format!("salon parent {parent} introuvable")));
    }
    let before: BTreeSet<u32> = st.channels.keys().copied().collect();
    let json = blocking(move || {
        let pw = match password { Some(p) if !p.is_empty() => PasswordChange::Set(riftcom_protocol::Secret(p)), _ => PasswordChange::Keep };
        let want = name.clone();
        let want_groups = sorted(&groups);
        let id = gw.exec(
            T,
            |ses| ses.save_channel(0, parent, &name, max_users, bitrate, pw, groups),
            |_, st| {
                let c = st.channels.values().find(|c| c.name == want && c.parent == parent && !before.contains(&c.id))?;
                // Les rôles d'accès arrivent dans un message à part, juste après le salon : on les attend aussi.
                (want_groups.is_empty() || st.channel_access.get(&c.id).map(|g| sorted(g)) == Some(want_groups.clone())).then_some(c.id)
            },
        )?;
        let st = gw.snapshot();
        Ok(channel_json(&st, &st.channels[&id]))
    })
    .await?;
    Ok((StatusCode::CREATED, Json(json)))
}

async fn patch_channel(s: Caller, Path(id): Path<u32>, Json(b): Json<Value>) -> Res {
    as_object(&b)?;
    let gw = s.gw.clone();
    let st = gw.snapshot();
    let cur = st.channels.get(&id).ok_or_else(|| ApiError::not_found(format!("salon {id} introuvable")))?.clone();
    let name = field_str(&b, "name")?.unwrap_or_else(|| cur.name.clone());
    let max_users = field_u16(&b, "max_users")?.unwrap_or(cur.max_users);
    let bitrate = field_u16(&b, "bitrate_kbps")?.unwrap_or(cur.bitrate_kbps);
    let groups_known = st.channel_access.contains_key(&id);
    let groups = match field_list(&b, "groups")? {
        Some(g) => g,
        None if groups_known => st.channel_access[&id].clone(),
        None => Vec::new(),
    };
    if b.get("groups").is_none() && !groups_known && cur.restricted {
        return Err(ApiError(StatusCode::FORBIDDEN, "les rôles d'accès de ce salon ne sont pas visibles avec les droits actuels : précise « groups »".into()));
    }
    // mot de passe : absent = inchangé ; null ou "" = retiré ; texte = défini
    let (pw, want_pw) = match b.get("password") {
        None => (PasswordChange::Keep, cur.has_password),
        Some(Value::Null) => (PasswordChange::Clear, false),
        Some(Value::String(p)) if p.is_empty() => (PasswordChange::Clear, false),
        Some(Value::String(p)) => (PasswordChange::Set(riftcom_protocol::Secret(p.clone())), true),
        Some(_) => return Err(ApiError::bad("« password » doit être un texte ou null")),
    };
    let parent = cur.parent;
    let want = (name.clone(), max_users, bitrate, sorted(&groups), want_pw);
    let json = blocking(move || {
        gw.exec(
            T,
            |ses| ses.save_channel(id, parent, &name, max_users, bitrate, pw, groups),
            |_, st| {
                let c = st.channels.get(&id)?;
                let acc = sorted(st.channel_access.get(&id).map(Vec::as_slice).unwrap_or(&[]));
                let groups_ok = !st.channel_access.contains_key(&id) && want.3.is_empty() || acc == want.3;
                (c.name == want.0 && c.max_users == want.1 && c.bitrate_kbps == want.2 && c.has_password == want.4 && groups_ok).then_some(())
            },
        )?;
        let st = gw.snapshot();
        Ok(channel_json(&st, &st.channels[&id]))
    })
    .await?;
    Ok(Json(json))
}

async fn delete_channel(s: Caller, Path(id): Path<u32>) -> Res {
    let gw = s.gw.clone();
    if !gw.snapshot().channels.contains_key(&id) {
        return Err(ApiError::not_found(format!("salon {id} introuvable")));
    }
    blocking(move || gw.exec(T, |ses| ses.delete_channel(id), |_, st| (!st.channels.contains_key(&id)).then_some(()))).await?;
    Ok(Json(json!({ "deleted": id })))
}

async fn move_channel(s: Caller, Path(id): Path<u32>, Json(b): Json<Value>) -> Res {
    as_object(&b)?;
    let gw = s.gw.clone();
    if !gw.snapshot().channels.contains_key(&id) {
        return Err(ApiError::not_found(format!("salon {id} introuvable")));
    }
    let parent = match b.get("parent") {
        None => return Err(ApiError::bad("« parent » est obligatoire (numéro de salon, ou null pour la racine)")),
        Some(Value::Null) => NO_PARENT,
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| ApiError::bad("« parent » doit être un numéro de salon (ou null)"))?,
    };
    let index = field_u16(&b, "index")?.unwrap_or(u16::MAX);
    let json = blocking(move || {
        gw.exec(
            T,
            |ses| ses.move_channel(id, parent, index),
            |_, st| {
                let c = st.channels.get(&id)?;
                let last = st.channels.values().filter(|o| o.parent == parent).count().saturating_sub(1) as u16;
                (c.parent == parent && (index == u16::MAX || c.position == index.min(last))).then_some(())
            },
        )?;
        let st = gw.snapshot();
        Ok(channel_json(&st, &st.channels[&id]))
    })
    .await?;
    Ok(Json(json))
}

async fn default_channel(s: Caller, Path(id): Path<u32>) -> Res {
    let gw = s.gw.clone();
    if !gw.snapshot().channels.contains_key(&id) {
        return Err(ApiError::not_found(format!("salon {id} introuvable")));
    }
    blocking(move || gw.exec(T, |ses| ses.set_default_channel(id), |_, st| (st.channels.get(&id).is_some_and(|c| c.is_default) && st.channels.values().filter(|c| c.is_default).count() == 1).then_some(()))).await?;
    Ok(Json(json!({ "default": id })))
}

#[derive(Deserialize)]
struct ExportQuery {
    #[serde(default)]
    passwords: bool,
}

async fn export_channels(s: Caller, Query(q): Query<ExportQuery>) -> Result<Response, ApiError> {
    let gw = s.gw.clone();
    let text = blocking(move || {
        gw.exec(Duration::from_secs(15), |ses| ses.request_channels_export(q.passwords), |ev, _| match ev {
            Some(Event::ChannelsExported { json }) => Some(json.clone()),
            _ => None,
        })
    })
    .await?;
    Ok(([(header::CONTENT_TYPE, "application/json")], text).into_response())
}

#[derive(Deserialize)]
struct ImportQuery {
    #[serde(default)]
    replace: bool,
}

async fn import_channels(s: Caller, Query(q): Query<ImportQuery>, body: String) -> Res {
    if body.trim().is_empty() {
        return Err(ApiError::bad("corps vide : envoie le JSON de la liste des salons"));
    }
    if body.len() > riftcom_protocol::MAX_DOC {
        return Err(ApiError(StatusCode::PAYLOAD_TOO_LARGE, format!("fichier trop gros (maximum {} Ko)", riftcom_protocol::MAX_DOC / 1024)));
    }
    let gw = s.gw.clone();
    let (ok, text) = blocking(move || {
        gw.exec(
            Duration::from_secs(20),
            |ses| {
                ses.import_channels(&body, q.replace);
            },
            |ev, _| match ev {
                Some(Event::ChannelsImported { ok, text }) => Some((*ok, text.clone())),
                _ => None,
            },
        )
    })
    .await?;
    if ok { Ok(Json(json!({ "result": text }))) } else { Err(ApiError::refused(text)) }
}

// ------------------------------------------------------------------ rôles

fn check_role_name(name: &str) -> Result<(), ApiError> {
    if name.is_empty() || name.len() > riftcom_protocol::MAX_GROUP_NAME || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(ApiError::bad("nom de rôle invalide (lettres, chiffres, _ et - uniquement)"));
    }
    Ok(())
}

async fn create_role(s: Caller, Json(b): Json<Value>) -> Result<(StatusCode, Json<Value>), ApiError> {
    as_object(&b)?;
    let name = field_str(&b, "name")?.ok_or_else(|| ApiError::bad("« name » est obligatoire"))?;
    check_role_name(&name)?;
    let display = field_str(&b, "display")?.unwrap_or_else(|| name.clone());
    let color = field_str(&b, "color")?.unwrap_or_else(|| "#94a3b8".into());
    let priority = field_u16(&b, "priority")?.ok_or_else(|| ApiError::bad("« priority » est obligatoire"))?;
    let perms = field_list(&b, "permissions")?.unwrap_or_default();
    let gw = s.gw.clone();
    if gw.snapshot().groups.contains_key(&name) {
        return Err(ApiError(StatusCode::CONFLICT, format!("le rôle « {name} » existe déjà")));
    }
    let want = sorted(&perms);
    let json = blocking(move || {
        let n = name.clone();
        gw.exec(T, |ses| ses.save_group(true, &name, &display, &color, priority, perms), |_, st| {
            st.groups.contains_key(&n).then_some(()).filter(|_| sorted(st.group_perms.get(&n).map(Vec::as_slice).unwrap_or(&[])) == want || !st.group_perms.contains_key(&n) && want.is_empty())
        })?;
        let st = gw.snapshot();
        Ok(role_json(&st, &st.groups[&n]))
    })
    .await?;
    Ok((StatusCode::CREATED, Json(json)))
}

async fn patch_role(s: Caller, Path(name): Path<String>, Json(b): Json<Value>) -> Res {
    as_object(&b)?;
    let gw = s.gw.clone();
    let st = gw.snapshot();
    let cur = st.groups.get(&name).ok_or_else(|| ApiError::not_found(format!("rôle « {name} » introuvable")))?.clone();
    let perms = match field_list(&b, "permissions")? {
        Some(p) => p,
        None => st.group_perms.get(&name).cloned().ok_or_else(|| ApiError(StatusCode::FORBIDDEN, "les permissions de ce rôle ne sont pas visibles avec les droits actuels : précise « permissions »".into()))?,
    };
    let display = field_str(&b, "display")?.unwrap_or_else(|| cur.display.clone());
    let color = field_str(&b, "color")?.unwrap_or_else(|| cur.color.clone());
    let priority = field_u16(&b, "priority")?.unwrap_or(cur.priority);
    let want = (display.clone(), color.clone(), priority, sorted(&perms));
    let json = blocking(move || {
        let n = name.clone();
        gw.exec(T, |ses| ses.save_group(false, &name, &display, &color, priority, perms), |_, st| {
            let g = st.groups.get(&n)?;
            (g.display == want.0 && g.color == want.1 && g.priority == want.2 && sorted(st.group_perms.get(&n).map(Vec::as_slice).unwrap_or(&[])) == want.3).then_some(())
        })?;
        let st = gw.snapshot();
        Ok(role_json(&st, &st.groups[&n]))
    })
    .await?;
    Ok(Json(json))
}

async fn delete_role(s: Caller, Path(name): Path<String>) -> Res {
    let gw = s.gw.clone();
    if !gw.snapshot().groups.contains_key(&name) {
        return Err(ApiError::not_found(format!("rôle « {name} » introuvable")));
    }
    let n = name.clone();
    blocking(move || gw.exec(T, |ses| ses.delete_group(&n), |_, st| (!st.groups.contains_key(&n)).then_some(()))).await?;
    Ok(Json(json!({ "deleted": name })))
}

// ------------------------------------------------------------------ utilisateurs et clés

async fn add_user_role(s: Caller, Path(user): Path<String>, Json(b): Json<Value>) -> Res {
    as_object(&b)?;
    let role = field_str(&b, "role")?.ok_or_else(|| ApiError::bad("« role » est obligatoire"))?;
    change_user_role(s, user, role, true).await
}

async fn remove_user_role(s: Caller, Path((user, role)): Path<(String, String)>) -> Res {
    change_user_role(s, user, role, false).await
}

async fn change_user_role(s: Caller, user: String, role: String, member: bool) -> Res {
    let gw = s.gw.clone();
    let st = gw.snapshot();
    let session = resolve_user(&st, &user)?;
    if !st.groups.contains_key(&role) {
        return Err(ApiError::not_found(format!("rôle « {role} » introuvable")));
    }
    let json = blocking(move || {
        let r = role.clone();
        gw.exec(T, |ses| ses.set_group(session, &role, member), |_, st| st.users.get(&session).filter(|u| u.groups.contains(&r) == member).map(|_| ()))?;
        Ok(user_json(&gw.snapshot().users[&session]))
    })
    .await?;
    Ok(Json(json))
}

async fn move_user(s: Caller, Path(user): Path<String>, Json(b): Json<Value>) -> Res {
    as_object(&b)?;
    let gw = s.gw.clone();
    let st = gw.snapshot();
    let session = resolve_user(&st, &user)?;
    let channel = b.get("channel").and_then(Value::as_u64).and_then(|n| u32::try_from(n).ok()).ok_or_else(|| ApiError::bad("« channel » est obligatoire (numéro de salon)"))?;
    if !st.channels.contains_key(&channel) {
        return Err(ApiError::not_found(format!("salon {channel} introuvable")));
    }
    let json = blocking(move || {
        gw.exec(T, |ses| ses.move_users(vec![session], channel), |_, st| st.users.get(&session).filter(|u| u.channel == channel).map(|_| ()))?;
        Ok(user_json(&gw.snapshot().users[&session]))
    })
    .await?;
    Ok(Json(json))
}

async fn create_token(s: Caller, Json(b): Json<Value>) -> Result<(StatusCode, Json<Value>), ApiError> {
    as_object(&b)?;
    let role = field_str(&b, "role")?.ok_or_else(|| ApiError::bad("« role » est obligatoire"))?;
    let gw = s.gw.clone();
    let json = blocking(move || {
        gw.exec(T, |ses| ses.create_token(&role), |ev, _| match ev {
            Some(Event::TokenCreated { group, token }) => Some(json!({ "role": group, "token": token, "single_use": true })),
            _ => None,
        })
    })
    .await?;
    Ok((StatusCode::CREATED, Json(json)))
}

// ------------------------------------------------------------------ routes

pub fn router(state: AppState) -> Router {
    Router::new()
        .route("/v1/me", get(me))
        .route("/v1/channels", get(list_channels).post(create_channel))
        .route("/v1/channels/export", get(export_channels))
        .route("/v1/channels/import", post(import_channels))
        .route("/v1/channels/:id", get(get_channel).patch(patch_channel).delete(delete_channel))
        .route("/v1/channels/:id/move", post(move_channel))
        .route("/v1/channels/:id/default", post(default_channel))
        .route("/v1/users", get(list_users))
        .route("/v1/users/:user/roles", post(add_user_role))
        .route("/v1/users/:user/roles/:role", axum::routing::delete(remove_user_role))
        .route("/v1/users/:user/move", post(move_user))
        .route("/v1/roles", get(list_roles).post(create_role))
        .route("/v1/roles/:name", axum::routing::patch(patch_role).delete(delete_role))
        .route("/v1/tokens", post(create_token))
        .layer(DefaultBodyLimit::max(riftcom_protocol::MAX_DOC + 4096))
        .layer(middleware::from_fn_with_state(state.clone(), auth))
        .with_state(state)
}
