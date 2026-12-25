//! First-run setup, login, sessions.

use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use argon2::password_hash::phc::PasswordHash;
use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::Argon2;
use axum::extract::{ConnectInfo, FromRequestParts, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::{Extension, Json};
use rusqlite::{params, OptionalExtension};
use serde::Deserialize;
use serde_json::json;

use super::{ApiError, ApiResult, ApiState};
use crate::db::{now_ms, Db};
use crate::i18n::Text;

const COOKIE: &str = "addns_session";
const SESSION_DAYS: i64 = 30;
const MAX_FAILS: u32 = 5;
const LOCKOUT: Duration = Duration::from_secs(30);
const SETUP_MAX_FAILS: u32 = 10;
const SETUP_LOCKOUT: Duration = Duration::from_secs(60);

/// Argon2 is slow and memory hungry on purpose: run it off the async workers,
/// at most two at a time, so a login flood never starves DNS.
static HASH_SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(2);

async fn hashing<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> anyhow::Result<T> {
    let _slot = HASH_SLOTS.acquire().await?;
    Ok(tokio::task::spawn_blocking(f).await?)
}

pub async fn user_exists(db: &Db) -> anyhow::Result<bool> {
    db.call(|c| c.query_row("SELECT COUNT(*) FROM users", [], |r| r.get::<_, i64>(0)).map(|n| n > 0)).await
}

fn session_token(headers: &HeaderMap) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|kv| {
        let (k, v) = kv.trim().split_once('=')?;
        (k == COOKIE).then(|| v.to_string())
    })
}

async fn session_valid(api: &ApiState, headers: &HeaderMap) -> anyhow::Result<bool> {
    Ok(match session_token(headers) {
        Some(t) => api
            .app
            .db
            .call(move |c| c.query_row("SELECT COUNT(*) FROM sessions WHERE token = ?1 AND expires > ?2", params![t, now_ms()], |r| r.get::<_, i64>(0)))
            .await?
            > 0,
        None => false,
    })
}

fn unauthorized() -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, Text::new("Entre no painel para continuar", "Sign in to the panel to continue", "Inicia sesión en el panel para continuar"))
}

/// Logged-in user; rejects with 401 otherwise.
pub struct AuthUser(pub String);

impl FromRequestParts<Arc<ApiState>> for AuthUser {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &Arc<ApiState>) -> Result<Self, Self::Rejection> {
        let token = session_token(&parts.headers).ok_or_else(unauthorized)?;
        let user: Option<String> = state
            .app
            .db
            .call(move |c| {
                c.query_row("SELECT username FROM sessions WHERE token = ?1 AND expires > ?2", params![token, now_ms()], |r| r.get(0))
                    .optional()
            })
            .await?;
        user.map(AuthUser).ok_or_else(unauthorized)
    }
}

pub async fn status(State(api): State<Arc<ApiState>>, headers: HeaderMap) -> ApiResult<Json<serde_json::Value>> {
    let setup_needed = !user_exists(&api.app.db).await?;
    let logged_in = session_valid(&api, &headers).await?;
    let language = crate::i18n::saved(&api.app).await?.map(|l| l.code());
    Ok(Json(json!({ "setup_needed": setup_needed, "logged_in": logged_in, "language": language })))
}

#[derive(Deserialize)]
pub struct LanguageBody {
    language: String,
}

/// Configurações > Geral, and the first access screen: before the admin
/// exists anyone may choose (same trust as creating the access); after, only
/// a logged-in session.
pub async fn language_put(State(api): State<Arc<ApiState>>, headers: HeaderMap, Json(b): Json<LanguageBody>) -> ApiResult<StatusCode> {
    if user_exists(&api.app.db).await? && !session_valid(&api, &headers).await? {
        return Err(unauthorized());
    }
    let lang = crate::i18n::Lang::parse(&b.language).ok_or_else(|| ApiError::new(StatusCode::BAD_REQUEST, Text::new("Idioma desconhecido", "Unknown language", "Idioma desconocido")))?;
    crate::i18n::save_lang(&api.app, lang).await?;
    // category blocks carry the service name, in the language of the last rebuild
    let app = api.app.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::updater::rebuild_engine(&app).await {
            tracing::warn!("falha ao recarregar regras: {e:#}");
        }
    });
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct SetupBody {
    code: String,
    username: String,
    password: String,
}

pub async fn setup(State(api): State<Arc<ApiState>>, Json(b): Json<SetupBody>) -> ApiResult<StatusCode> {
    if user_exists(&api.app.db).await? {
        return Err(ApiError::new(StatusCode::CONFLICT, Text::new("O acesso já foi criado", "The access was already created", "El acceso ya fue creado")));
    }
    {
        let mut fails = api.setup_fail.lock().unwrap_or_else(|e| e.into_inner());
        if fails.1.elapsed() >= SETUP_LOCKOUT {
            fails.0 = 0;
        }
        if fails.0 >= SETUP_MAX_FAILS {
            return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, Text::new("Muitas tentativas. Espere 1 minuto", "Too many attempts. Wait 1 minute", "Demasiados intentos. Espera 1 minuto")));
        }
        if api.setup_code().as_deref() != Some(b.code.trim()) {
            *fails = (fails.0 + 1, Instant::now());
            return Err(ApiError::new(StatusCode::FORBIDDEN, Text::new("Código errado. Veja o código no log do servidor", "Wrong code. Look for the code in the server log", "Código incorrecto. Busca el código en el registro del servidor")));
        }
    }
    let username = b.username.trim().to_string();
    if username.is_empty() {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, Text::new("Informe um usuário", "Enter a username", "Escribe un usuario")));
    }
    if b.password.chars().count() < 8 {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, Text::new("A senha precisa ter pelo menos 8 caracteres", "The password needs at least 8 characters", "La contraseña necesita al menos 8 caracteres")));
    }
    let password = b.password;
    let hash = hashing(move || Argon2::default().hash_password(password.as_bytes()).map(|h| h.to_string()))
        .await?
        .map_err(|e| anyhow::anyhow!("hash: {e}"))?;
    api.app.db.call(move |c| c.execute("INSERT INTO users (username, pw_hash) VALUES (?1, ?2)", params![username, hash])).await?;
    api.take_setup_code();
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
pub struct LoginBody {
    username: String,
    password: String,
}

fn client_ip(ci: &Option<Extension<ConnectInfo<SocketAddr>>>) -> IpAddr {
    ci.as_ref().map(|Extension(ConnectInfo(a))| a.ip()).unwrap_or(IpAddr::from([0, 0, 0, 0]))
}

pub async fn login(
    State(api): State<Arc<ApiState>>,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    Json(b): Json<LoginBody>,
) -> ApiResult<impl IntoResponse> {
    let ip = client_ip(&ci);
    // Count the attempt before checking the password, so parallel requests
    // cannot all slip past the limit. A correct password clears it.
    {
        let mut fails = api.login_fail.lock().unwrap_or_else(|e| e.into_inner());
        let e = fails.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= LOCKOUT {
            e.0 = 0;
        }
        if e.0 >= MAX_FAILS {
            return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, Text::new("Muitas tentativas. Espere 30 segundos", "Too many attempts. Wait 30 seconds", "Demasiados intentos. Espera 30 segundos")));
        }
        *e = (e.0 + 1, Instant::now());
    }
    let username = b.username.trim().to_string();
    let u = username.clone();
    let hash: Option<String> = api
        .app
        .db
        .call(move |c| c.query_row("SELECT pw_hash FROM users WHERE username = ?1", [u], |r| r.get(0)).optional())
        .await?;
    let password = b.password;
    let ok = match hash {
        Some(h) => hashing(move || PasswordHash::new(&h).map(|p| Argon2::default().verify_password(password.as_bytes(), &p).is_ok()).unwrap_or(false)).await?,
        None => false,
    };
    if !ok {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, Text::new("Usuário ou senha errados", "Wrong username or password", "Usuario o contraseña incorrectos")));
    }
    api.login_fail.lock().unwrap_or_else(|e| e.into_inner()).remove(&ip);
    let token: String = rand::random::<[u8; 32]>().iter().map(|b| format!("{b:02x}")).collect();
    let t = token.clone();
    let expires = now_ms() + SESSION_DAYS * 86_400_000;
    api.app
        .db
        .call(move |c| {
            c.execute("DELETE FROM sessions WHERE expires < ?1", [now_ms()])?;
            c.execute("INSERT INTO sessions (token, username, expires) VALUES (?1, ?2, ?3)", params![t, username, expires])
        })
        .await?;
    let cookie = format!("{COOKIE}={token}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}", SESSION_DAYS * 86_400);
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

#[derive(Deserialize)]
pub struct PasswordBody {
    current: String,
    new: String,
}

/// Changes the logged-in user's password. Keeps this session, ends every other one.
pub async fn change_password(
    user: AuthUser,
    State(api): State<Arc<ApiState>>,
    ci: Option<Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(b): Json<PasswordBody>,
) -> ApiResult<StatusCode> {
    if b.new.chars().count() < 8 {
        return Err(ApiError::new(StatusCode::BAD_REQUEST, Text::new("A nova senha precisa ter pelo menos 8 caracteres", "The new password needs at least 8 characters", "La nueva contraseña necesita al menos 8 caracteres")));
    }
    let ip = client_ip(&ci);
    {
        // Same limit as the login, so a stolen session cannot guess the password.
        let mut fails = api.login_fail.lock().unwrap_or_else(|e| e.into_inner());
        let e = fails.entry(ip).or_insert((0, Instant::now()));
        if e.1.elapsed() >= LOCKOUT {
            e.0 = 0;
        }
        if e.0 >= MAX_FAILS {
            return Err(ApiError::new(StatusCode::TOO_MANY_REQUESTS, Text::new("Muitas tentativas. Espere 30 segundos", "Too many attempts. Wait 30 seconds", "Demasiados intentos. Espera 30 segundos")));
        }
        *e = (e.0 + 1, Instant::now());
    }
    let username = user.0;
    let u = username.clone();
    let hash: String = api.app.db.call(move |c| c.query_row("SELECT pw_hash FROM users WHERE username = ?1", [u], |r| r.get(0))).await?;
    let current = b.current;
    let ok = hashing(move || PasswordHash::new(&hash).map(|p| Argon2::default().verify_password(current.as_bytes(), &p).is_ok()).unwrap_or(false)).await?;
    if !ok {
        return Err(ApiError::new(StatusCode::FORBIDDEN, Text::new("A senha atual está errada", "The current password is wrong", "La contraseña actual es incorrecta")));
    }
    api.login_fail.lock().unwrap_or_else(|e| e.into_inner()).remove(&ip);
    let new = b.new;
    let new_hash = hashing(move || Argon2::default().hash_password(new.as_bytes()).map(|h| h.to_string()))
        .await?
        .map_err(|e| anyhow::anyhow!("hash: {e}"))?;
    let keep = session_token(&headers).unwrap_or_default();
    api.app
        .db
        .call(move |c| {
            let tx = c.transaction()?;
            tx.execute("UPDATE users SET pw_hash = ?1 WHERE username = ?2", params![new_hash, username])?;
            tx.execute("DELETE FROM sessions WHERE username = ?1 AND token <> ?2", params![username, keep])?;
            tx.commit()
        })
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

pub async fn logout(State(api): State<Arc<ApiState>>, headers: HeaderMap) -> ApiResult<impl IntoResponse> {
    if let Some(t) = session_token(&headers) {
        api.app.db.call(move |c| c.execute("DELETE FROM sessions WHERE token = ?1", [t])).await?;
    }
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    Ok((StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]))
}

pub async fn me(user: AuthUser) -> Json<serde_json::Value> {
    Json(json!({ "username": user.0 }))
}
