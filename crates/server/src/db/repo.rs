//! CRUD for lists, rules, upstreams, clients and settings.

use rusqlite::{params, OptionalExtension};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{now_ms, Db};
use crate::upstream::{UpstreamConfig, UpstreamKind};
use addns_core::engine::ListId;

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("duplicado")]
    Duplicate,
    #[error("não encontrado")]
    NotFound,
    #[error(transparent)]
    Other(#[from] anyhow::Error),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuleKind {
    Block,
    Allow,
}

impl RuleKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            RuleKind::Block => "block",
            RuleKind::Allow => "allow",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub id: i64,
    pub kind: RuleKind,
    pub domain: String,
    pub created: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListRow {
    pub id: ListId,
    pub name: String,
    pub url: String,
    pub enabled: bool,
    pub rule_count: i64,
    pub last_updated: Option<i64>,
    pub last_error: Option<String>,
    /// Domains this list puts in use, counted in the order the lists were turned on
    /// (filled by the API from the last rebuild).
    pub in_use: Option<usize>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Client {
    pub ip: String,
    pub name: Option<String>,
}

pub struct SeenClient {
    pub ip: String,
    pub name: Option<String>,
    /// Start of the last hour it used DNS.
    pub last_seen_ms: Option<i64>,
}

fn is_unique_violation(e: &rusqlite::Error) -> bool {
    matches!(e, rusqlite::Error::SqliteFailure(f, _) if f.code == rusqlite::ErrorCode::ConstraintViolation)
}

impl Db {
    pub async fn lists_all(&self) -> anyhow::Result<Vec<ListRow>> {
        self.call(|c| {
            let mut st = c.prepare("SELECT id, name, url, enabled, rule_count, last_updated, last_error FROM lists ORDER BY position, id")?;
            let rows = st.query_map([], |r| {
                Ok(ListRow {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    url: r.get(2)?,
                    enabled: r.get(3)?,
                    rule_count: r.get(4)?,
                    last_updated: r.get(5)?,
                    last_error: r.get(6)?,
                    in_use: None,
                })
            })?;
            rows.collect()
        })
        .await
    }

    pub async fn list_get(&self, id: ListId) -> anyhow::Result<Option<ListRow>> {
        Ok(self.lists_all().await?.into_iter().find(|l| l.id == id))
    }

    pub async fn list_insert(&self, name: &str, url: &str) -> anyhow::Result<ListId> {
        let (name, url) = (name.to_string(), url.to_string());
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute("INSERT INTO lists (name, url, enabled) VALUES (?1, ?2, 1)", params![name, url])?;
            let id = tx.last_insert_rowid();
            tx.execute("INSERT OR REPLACE INTO list_enabled_at (id, ts) VALUES (?1, ?2)", params![id, now_ms()])?;
            tx.commit()?;
            Ok(id)
        })
        .await
    }

    pub async fn list_set_enabled(&self, id: ListId, enabled: bool) -> anyhow::Result<bool> {
        self.call(move |c| {
            let tx = c.transaction()?;
            if enabled {
                // Turned on now goes last; one that is already on keeps its place.
                tx.execute(
                    "INSERT INTO list_enabled_at (id, ts) SELECT id, ?2 FROM lists WHERE id = ?1 AND enabled = 0
                     ON CONFLICT(id) DO UPDATE SET ts = excluded.ts",
                    params![id, now_ms()],
                )?;
                tx.execute("INSERT OR IGNORE INTO list_enabled_at (id, ts) SELECT id, ?2 FROM lists WHERE id = ?1", params![id, now_ms()])?;
            } else {
                tx.execute("DELETE FROM list_enabled_at WHERE id = ?1", [id])?;
            }
            let changed = tx.execute("UPDATE lists SET enabled = ?2 WHERE id = ?1", params![id, enabled])? > 0;
            tx.commit()?;
            Ok(changed)
        })
        .await
    }

    /// Ids of the enabled lists, in the order they were turned on.
    pub async fn lists_enabled_order(&self) -> anyhow::Result<Vec<ListId>> {
        self.call(|c| {
            let mut st = c.prepare(
                "SELECT l.id FROM lists l LEFT JOIN list_enabled_at e ON e.id = l.id
                 WHERE l.enabled = 1 ORDER BY e.ts IS NULL, e.ts, l.position, l.id",
            )?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect()
        })
        .await
    }

    /// `error = None` marks a successful update (rule_count and last_updated set).
    pub async fn list_set_status(&self, id: ListId, rule_count: usize, error: Option<String>) -> anyhow::Result<()> {
        self.call(move |c| {
            match error {
                None => c.execute(
                    "UPDATE lists SET rule_count = ?2, last_updated = ?3, last_error = NULL WHERE id = ?1",
                    params![id, rule_count as i64, now_ms()],
                )?,
                Some(e) => c.execute("UPDATE lists SET last_error = ?2 WHERE id = ?1", params![id, e])?,
            };
            Ok(())
        })
        .await
    }

    pub async fn list_delete(&self, id: ListId) -> anyhow::Result<bool> {
        self.call(move |c| {
            c.execute("DELETE FROM list_enabled_at WHERE id = ?1", [id])?;
            Ok(c.execute("DELETE FROM lists WHERE id = ?1", [id])? > 0)
        })
        .await
    }

    pub async fn rules_all(&self) -> anyhow::Result<Vec<Rule>> {
        self.call(|c| {
            let mut st = c.prepare("SELECT id, kind, domain, created FROM rules ORDER BY created DESC, id DESC")?;
            let rows = st.query_map([], |r| {
                let kind: String = r.get(1)?;
                Ok(Rule {
                    id: r.get(0)?,
                    kind: if kind == "allow" { RuleKind::Allow } else { RuleKind::Block },
                    domain: r.get(2)?,
                    created: r.get(3)?,
                })
            })?;
            rows.collect()
        })
        .await
    }

    pub async fn rule_add(&self, kind: RuleKind, domain: &str) -> Result<i64, RepoError> {
        let domain = domain.to_string();
        let res = self
            .call(move |c| match c.execute(
                "INSERT INTO rules (kind, domain, created) VALUES (?1, ?2, ?3)",
                params![kind.as_str(), domain, now_ms()],
            ) {
                Ok(_) => Ok(Ok(c.last_insert_rowid())),
                Err(e) if is_unique_violation(&e) => Ok(Err(RepoError::Duplicate)),
                Err(e) => Err(e),
            })
            .await?;
        res
    }

    pub async fn rule_delete(&self, id: i64) -> anyhow::Result<bool> {
        self.call(move |c| Ok(c.execute("DELETE FROM rules WHERE id = ?1", [id])? > 0)).await
    }

    pub async fn rule_delete_by_domain(&self, kind: RuleKind, domain: &str) -> anyhow::Result<bool> {
        let domain = domain.to_string();
        self.call(move |c| Ok(c.execute("DELETE FROM rules WHERE kind = ?1 AND domain = ?2", params![kind.as_str(), domain])? > 0))
            .await
    }

    pub async fn upstreams_all(&self) -> anyhow::Result<Vec<UpstreamConfig>> {
        self.call(|c| {
            let mut st = c.prepare("SELECT name, kind, addr FROM upstreams ORDER BY position")?;
            let rows = st.query_map([], |r| {
                let kind: String = r.get(1)?;
                Ok(UpstreamConfig { name: r.get(0)?, kind: UpstreamKind::parse(&kind).unwrap_or(UpstreamKind::Udp), addr: r.get(2)? })
            })?;
            rows.collect()
        })
        .await
    }

    pub async fn upstreams_replace(&self, ups: Vec<UpstreamConfig>) -> anyhow::Result<()> {
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM upstreams", [])?;
            for (i, u) in ups.iter().enumerate() {
                tx.execute(
                    "INSERT INTO upstreams (position, name, kind, addr) VALUES (?1, ?2, ?3, ?4)",
                    params![i as i64, u.name, u.kind.as_str(), u.addr],
                )?;
            }
            tx.commit()
        })
        .await
    }

    pub async fn clients_all(&self) -> anyhow::Result<Vec<Client>> {
        self.call(|c| {
            let mut st = c.prepare("SELECT ip, name FROM clients ORDER BY ip")?;
            let rows = st.query_map([], |r| Ok(Client { ip: r.get(0)?, name: r.get(1)? }))?;
            rows.collect()
        })
        .await
    }

    /// Devices that asked DNS since `since_ms`, plus the named ones (the Aparelhos list),
    /// minus the deleted ones that have not used DNS since.
    pub async fn clients_seen(&self, since_ms: i64) -> anyhow::Result<Vec<SeenClient>> {
        self.call(move |c| {
            let mut st = c.prepare(
                "SELECT ip, name, last FROM (
                    SELECT x.ip AS ip,
                        (SELECT name FROM clients WHERE clients.ip = x.ip) AS name,
                        (SELECT MAX(hour_ts) FROM hourly h WHERE h.client = x.ip) AS last
                    FROM (SELECT DISTINCT client AS ip FROM hourly WHERE hour_ts >= ?1 UNION SELECT ip FROM clients) x
                ) y
                WHERE NOT EXISTS (SELECT 1 FROM client_hidden d WHERE d.ip = y.ip AND COALESCE(y.last, -1) < d.since_ms)
                ORDER BY ip",
            )?;
            let rows = st.query_map([since_ms], |r| Ok(SeenClient { ip: r.get(0)?, name: r.get(1)?, last_seen_ms: r.get(2)? }))?;
            rows.collect()
        })
        .await
    }

    /// Removes a device from the list (and its name). It comes back if it uses DNS in a later hour.
    pub async fn client_hide(&self, ip: &str) -> anyhow::Result<()> {
        let ip = ip.to_string();
        self.call(move |c| {
            let tx = c.transaction()?;
            tx.execute("DELETE FROM clients WHERE ip = ?1", [&ip])?;
            tx.execute("INSERT OR REPLACE INTO client_hidden (ip, since_ms) VALUES (?1, ?2)", params![ip, crate::db::now_ms()])?;
            tx.commit()
        })
        .await
    }

    /// Hides every listed device with no DNS use since `active_since_ms`. Returns how many.
    pub async fn clients_prune(&self, list_since_ms: i64, active_since_ms: i64) -> anyhow::Result<usize> {
        let stale: Vec<String> = self
            .clients_seen(list_since_ms)
            .await?
            .into_iter()
            // a device that is away keeps its name under its MAC until it comes back
            .filter(|c| !c.ip.starts_with(crate::devices::MAC_PREFIX) && c.last_seen_ms.is_none_or(|t| t < active_since_ms))
            .map(|c| c.ip)
            .collect();
        for ip in &stale {
            self.client_hide(ip).await?;
        }
        Ok(stale.len())
    }

    pub async fn client_set_name(&self, ip: &str, name: Option<String>) -> anyhow::Result<()> {
        let ip = ip.to_string();
        self.call(move |c| {
            c.execute(
                "INSERT INTO clients (ip, name) VALUES (?1, ?2) ON CONFLICT(ip) DO UPDATE SET name = excluded.name",
                params![ip, name],
            )?;
            // naming a deleted device brings it back to the list
            if name.is_some() {
                c.execute("DELETE FROM client_hidden WHERE ip = ?1", [&ip])?;
            }
            Ok(())
        })
        .await
    }

    pub async fn setting_get<T: DeserializeOwned + Send + 'static>(&self, key: &str) -> anyhow::Result<Option<T>> {
        let key = key.to_string();
        let raw: Option<String> = self
            .call(move |c| c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| r.get(0)).optional())
            .await?;
        Ok(match raw {
            Some(s) => Some(serde_json::from_str(&s)?),
            None => None,
        })
    }

    pub async fn setting_set<T: Serialize>(&self, key: &str, value: &T) -> anyhow::Result<()> {
        let (key, value) = (key.to_string(), serde_json::to_string(value)?);
        self.call(move |c| {
            c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
                params![key, value],
            )?;
            Ok(())
        })
        .await
    }
}
