//! L'API REST contre un vrai serveur Riftcom : on appelle le routeur directement (le chiffrement HTTPS est essayé à part, avec curl).

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use riftcom_api::{keys, router, AppState, Gateway};
use riftcom_client::net;
use riftcom_client::session::Session;
use riftcom_protocol::{Identity, ServerIdentity};
use riftcom_server::store::TokenStore;
use riftcom_server::{Config, Server};
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "secret-de-test";
const KEY: &str = "RFA-TEST";

struct Env {
    addr: String,
    tokens: std::path::PathBuf,
}

fn start_server() -> Env {
    let dir = std::env::temp_dir().join(format!("riftcom-api-test-{}-{:?}", std::process::id(), thread::current().id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tokens = dir.join("tokens.json");
    let (tx, rx) = std::sync::mpsc::channel();
    let cfg = Config {
        password: Some(PASSWORD.into()),
        identities_path: Some(dir.join("identities.json")),
        tokens_path: Some(tokens.clone()),
        channels_path: Some(dir.join("channels.json")),
        ..Config::default()
    };
    // Le serveur vit dans son propre thread et son propre runtime (le test, lui, est déjà dans un runtime).
    thread::spawn(move || {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let server = rt.block_on(Server::bind("127.0.0.1:0", ServerIdentity::generate(), cfg)).unwrap();
        tx.send(server.local_addr().unwrap().to_string()).unwrap();
        let _ = rt.block_on(server.run());
    });
    let addr = rx.recv().unwrap();
    Env { addr, tokens }
}

fn session(env: &Env, nick: &str, id: u8, role: &str) -> Session {
    let token = if role.is_empty() { String::new() } else { TokenStore::load(&env.tokens).unwrap().create(role).unwrap() };
    let mut trust = |_: &str, _: &[u8; 32]| true;
    let conn = net::connect(&env.addr, nick, 0, PASSWORD, &Identity::from_bytes([id; 32]), &token, &mut trust).unwrap();
    let s = Session::start(conn, false).unwrap();
    assert!(s.wait_synced(Duration::from_secs(3)));
    thread::sleep(Duration::from_millis(400)); // droits
    s
}

fn app(s: Session) -> axum::Router {
    let mut store = keys::KeyStore::default();
    store.add("test", KEY, "").unwrap();
    router(AppState::shared(Arc::new(Gateway::new(s)), store))
}

async fn call(app: &axum::Router, method: &str, path: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(path).header("authorization", format!("Bearer {KEY}"));
    let body = match body {
        Some(v) => {
            req = req.header("content-type", "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let resp = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = resp.status();
    let bytes = resp.into_body().collect().await.unwrap().to_bytes();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

fn ids(v: &Value, key: &str, field: &str) -> Vec<String> {
    v[key].as_array().unwrap().iter().map(|c| c[field].as_str().map(String::from).unwrap_or_else(|| c[field].to_string())).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_valid_api_key_is_required() {
    let env = start_server();
    let app = app(session(&env, "api", 1, "api"));
    let anon = |auth: Option<&str>| {
        let mut r = Request::builder().uri("/v1/me");
        if let Some(a) = auth {
            r = r.header("authorization", a);
        }
        r.body(Body::empty()).unwrap()
    };
    for auth in [None, Some("Bearer RFA-FAUX"), Some("Basic abc"), Some("Bearer ")] {
        let resp = app.clone().oneshot(anon(auth)).await.unwrap();
        assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{auth:?}");
    }
    let (st, me) = call(&app, "GET", "/v1/me", None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(me["roles"], json!(["api"]));
    assert!(me["permissions"].as_array().unwrap().iter().any(|p| p == "manage_channels"));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_api_role_manages_channels_and_nothing_else() {
    let env = start_server();
    let app = app(session(&env, "api", 1, "api"));

    // Lecture
    let (st, list) = call(&app, "GET", "/v1/channels", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(ids(&list, "channels", "name").contains(&"Lobby".to_string()));
    let lobby = list["channels"].as_array().unwrap().iter().find(|c| c["is_default"] == true).unwrap()["id"].as_u64().unwrap();
    assert!(call(&app, "GET", "/v1/channels/9999", None).await.0 == StatusCode::NOT_FOUND);

    // Création : un salon « catégorie », puis des sous-salons ; groupes d'accès, mot de passe, places
    let (st, course) = call(&app, "POST", "/v1/channels", Some(json!({ "name": "Course" }))).await;
    assert_eq!(st, StatusCode::CREATED, "{course}");
    assert_eq!(course["parent"], Value::Null);
    assert_eq!(course["bitrate_kbps"], 64);
    let cid = course["id"].as_u64().unwrap();
    let (st, a) = call(&app, "POST", "/v1/channels", Some(json!({ "name": "Stand A", "parent": cid, "max_users": 4, "bitrate_kbps": 96, "groups": ["commissaire"], "password": "sesame" }))).await;
    assert_eq!(st, StatusCode::CREATED, "{a}");
    assert_eq!((a["parent"].as_u64(), a["max_users"].as_u64(), a["has_password"].as_bool(), a["restricted"].as_bool()), (Some(cid), Some(4), Some(true), Some(true)));
    assert_eq!(a["groups"], json!(["commissaire"]));
    let aid = a["id"].as_u64().unwrap();
    assert!(!a.to_string().contains("sesame"), "le mot de passe n'est jamais renvoyé");

    // Erreurs : nom vide, parent inconnu, rôle inexistant, mauvais types
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!({ "name": "" }))).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!({ "name": "X", "parent": 4242 }))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!({ "name": "X", "groups": ["fantome"] }))).await.0, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!({ "name": 5 }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!({}))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", "/v1/channels", Some(json!([1]))).await.0, StatusCode::BAD_REQUEST);

    // Modification partielle : le reste est conservé ; mot de passe retiré avec null
    let (st, b) = call(&app, "PATCH", &format!("/v1/channels/{aid}"), Some(json!({ "name": "Stand 1", "password": null }))).await;
    assert_eq!(st, StatusCode::OK, "{b}");
    assert_eq!((b["name"].as_str(), b["has_password"].as_bool(), b["max_users"].as_u64(), b["bitrate_kbps"].as_u64()), (Some("Stand 1"), Some(false), Some(4), Some(96)));
    assert_eq!(b["groups"], json!(["commissaire"]), "les rôles d'accès sont conservés");
    let (_, c) = call(&app, "PATCH", &format!("/v1/channels/{aid}"), Some(json!({ "groups": [] }))).await;
    assert_eq!(c["restricted"], false);
    assert_eq!(call(&app, "PATCH", "/v1/channels/9999", Some(json!({ "name": "Z" }))).await.0, StatusCode::NOT_FOUND);

    // Déplacement, salon d'arrivée, suppression
    let (st, m) = call(&app, "POST", &format!("/v1/channels/{aid}/move"), Some(json!({ "parent": null, "index": 0 }))).await;
    assert_eq!((st, m["parent"].clone()), (StatusCode::OK, Value::Null));
    assert_eq!(call(&app, "POST", &format!("/v1/channels/{aid}/move"), Some(json!({}))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", &format!("/v1/channels/{cid}/default"), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, "DELETE", &format!("/v1/channels/{cid}"), None).await.0, StatusCode::UNPROCESSABLE_ENTITY, "on ne supprime pas le salon d'arrivée");
    assert_eq!(call(&app, "POST", &format!("/v1/channels/{lobby}/default"), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, "DELETE", &format!("/v1/channels/{aid}"), None).await.0, StatusCode::OK);
    assert_eq!(call(&app, "DELETE", &format!("/v1/channels/{aid}"), None).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "DELETE", &format!("/v1/channels/{cid}"), None).await.0, StatusCode::OK);

    // Ce rôle n'a pas manage_groups : lecture des rôles sans permissions détaillées, aucune écriture
    let (st, roles) = call(&app, "GET", "/v1/roles", None).await;
    assert_eq!(st, StatusCode::OK);
    assert!(roles["roles"].as_array().unwrap().iter().all(|r| r["permissions"].is_null()), "permissions invisibles sans manage_groups");
    let (st, e) = call(&app, "POST", "/v1/roles", Some(json!({ "name": "x", "priority": 5 }))).await;
    assert!(st == StatusCode::FORBIDDEN || st == StatusCode::GATEWAY_TIMEOUT, "{st} {e}");
    let (st, _) = call(&app, "POST", "/v1/tokens", Some(json!({ "role": "commissaire" }))).await;
    assert!(st == StatusCode::FORBIDDEN, "{st}");
}

#[tokio::test(flavor = "multi_thread")]
async fn an_admin_key_also_manages_roles_users_tokens_and_json_lists() {
    let env = start_server();
    let _bob = session(&env, "bob", 2, "");
    let app = app(session(&env, "root", 1, "admin"));

    // Utilisateurs : liste, puis rôle par identifiant stable, déplacement
    let (_, users) = call(&app, "GET", "/v1/users", None).await;
    let bob = users["users"].as_array().unwrap().iter().find(|u| u["nick"] == "bob").unwrap().clone();
    let uid = bob["uid"].as_str().unwrap().to_string();
    assert_eq!(uid.len(), 16);
    let (st, u) = call(&app, "POST", &format!("/v1/users/{uid}/roles"), Some(json!({ "role": "commissaire" }))).await;
    assert_eq!((st, u["roles"].clone()), (StatusCode::OK, json!(["commissaire"])));
    let (st, u) = call(&app, "DELETE", &format!("/v1/users/{uid}/roles/commissaire"), None).await;
    assert_eq!((st, u["roles"].clone()), (StatusCode::OK, json!([])));
    assert_eq!(call(&app, "POST", &format!("/v1/users/{uid}/roles"), Some(json!({ "role": "inconnu" }))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "POST", "/v1/users/000000000000dead/roles", Some(json!({ "role": "api" }))).await.0, StatusCode::NOT_FOUND);
    assert_eq!(call(&app, "POST", "/v1/users/pasunid/roles", Some(json!({ "role": "api" }))).await.0, StatusCode::BAD_REQUEST);
    let (st, u) = call(&app, "POST", &format!("/v1/users/{}/move", bob["session"]), Some(json!({ "channel": 3 }))).await;
    assert_eq!((st, u["channel"].clone()), (StatusCode::OK, json!(3)));

    // Rôles : création, modification partielle, lecture des permissions, suppression
    let (st, r) = call(&app, "POST", "/v1/roles", Some(json!({ "name": "pilote", "display": "Pilote", "priority": 10, "permissions": ["whisper"] }))).await;
    assert_eq!(st, StatusCode::CREATED, "{r}");
    assert_eq!(r["permissions"], json!(["whisper"]));
    assert_eq!(call(&app, "POST", "/v1/roles", Some(json!({ "name": "pilote", "priority": 10 }))).await.0, StatusCode::CONFLICT);
    assert_eq!(call(&app, "POST", "/v1/roles", Some(json!({ "name": "mauvais nom!", "priority": 10 }))).await.0, StatusCode::BAD_REQUEST);
    assert_eq!(call(&app, "POST", "/v1/roles", Some(json!({ "name": "x" }))).await.0, StatusCode::BAD_REQUEST, "priorité obligatoire");
    let (st, r) = call(&app, "PATCH", "/v1/roles/pilote", Some(json!({ "display": "Pilotes", "permissions": ["whisper", "kick"] }))).await;
    assert_eq!((st, r["display"].clone(), r["priority"].clone()), (StatusCode::OK, json!("Pilotes"), json!(10)), "{r}");
    assert_eq!(call(&app, "PATCH", "/v1/roles/fantome", Some(json!({}))).await.0, StatusCode::NOT_FOUND);
    let (_, roles) = call(&app, "GET", "/v1/roles", None).await;
    assert_eq!(ids(&roles, "roles", "name").first().map(String::as_str), Some("admin"), "du plus haut au plus bas");
    assert_eq!(call(&app, "DELETE", "/v1/roles/pilote", None).await.0, StatusCode::OK);
    assert_eq!(call(&app, "DELETE", "/v1/roles/pilote", None).await.0, StatusCode::NOT_FOUND);

    // Clé de privilège : à usage unique, rôle strictement inférieur
    let (st, t) = call(&app, "POST", "/v1/tokens", Some(json!({ "role": "commissaire" }))).await;
    assert_eq!(st, StatusCode::CREATED, "{t}");
    assert!(t["token"].as_str().unwrap().starts_with("RFC-") && t["single_use"] == true);
    assert_eq!(call(&app, "POST", "/v1/tokens", Some(json!({ "role": "admin" }))).await.0, StatusCode::FORBIDDEN);

    // Export / import
    let resp = app.clone().oneshot(Request::builder().uri("/v1/channels/export").header("authorization", format!("Bearer {KEY}")).body(Body::empty()).unwrap()).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers()["content-type"], "application/json");
    let exported = String::from_utf8(resp.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap();
    assert!(exported.contains("Lobby"));
    let import = |path: &str, body: &str| {
        Request::builder().method("POST").uri(path).header("authorization", format!("Bearer {KEY}")).body(Body::from(body.to_string())).unwrap()
    };
    let resp = app.clone().oneshot(import("/v1/channels/import", r#"{"version":1,"channels":[{"name":"Importé","children":[{"name":"Sous"}]}]}"#)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let (_, list) = call(&app, "GET", "/v1/channels", None).await;
    assert!(ids(&list, "channels", "name").contains(&"Sous".to_string()));
    let resp = app.clone().oneshot(import("/v1/channels/import", r#"{"version":1,"channels":[{"name":"A"},{"name":"B","access":{"groups":["fantome"]}}]}"#)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::UNPROCESSABLE_ENTITY, "tout ou rien");
    let (_, list2) = call(&app, "GET", "/v1/channels", None).await;
    assert_eq!(ids(&list2, "channels", "name"), ids(&list, "channels", "name"), "rien n'a changé");
    assert_eq!(app.clone().oneshot(import("/v1/channels/import", "  ")).await.unwrap().status(), StatusCode::BAD_REQUEST);
    let resp = app.clone().oneshot(import("/v1/channels/import?replace=true", &exported)).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK, "réimporter l'export en remplacement ramène l'état d'origine");
    let (_, list3) = call(&app, "GET", "/v1/channels", None).await;
    assert!(!ids(&list3, "channels", "name").contains(&"Sous".to_string()));
}
