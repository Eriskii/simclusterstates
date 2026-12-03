use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::game::flags::FlagSpec;

#[derive(Debug, Clone)]
pub struct OAuthClientKey {
    pub kid: String,
    pub jwk_private: String,
    pub active: bool,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct PendingOAuthState {
    pub state: String,
    pub pkce_verifier: String,
    pub dpop_jwk: String,
    pub did: Option<String>,
    pub handle: Option<String>,
    pub pds_url: String,
    pub auth_server: String,
    pub token_endpoint: String,
    pub issuer: String,
    pub dpop_nonce: Option<String>,
    pub client_key_kid: Option<String>,
    pub created_at: i64,
}

#[derive(Debug, Clone)]
pub struct Session {
    pub session_id: String,
    pub did: String,
    pub handle: String,
    pub pds_url: String,
    pub auth_server: String,
    pub issuer: String,
    pub token_endpoint: String,
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub dpop_jwk: String,
    pub auth_dpop_nonce: Option<String>,
    pub pds_dpop_nonce: Option<String>,
    pub client_key_kid: Option<String>,
    pub expires_at: i64,
    pub created_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NationRecord {
    pub did: String,
    pub handle: String,
    pub pds_url: String,
    pub at_uri: String,
    pub cid: Option<String>,
    pub name: String,
    pub pretitle: String,
    pub motto: String,
    pub currency: String,
    pub animal: String,
    pub capital: String,
    pub leader: String,
    pub religion: String,
    pub region: String,
    pub classification: String,
    pub population: i64,
    pub issues_answered: i64,
    pub flag: FlagSpec,
    /// Integer stat scores in 0..=1000 (representing 0.0..=100.0) for strict ATProto DAG-CBOR compliance.
    pub stats: BTreeMap<String, i64>,
    #[serde(default)]
    pub policies: Vec<String>,
    pub recent_headlines: Vec<String>,
    pub is_demo: bool,
    pub created_at: String,
    pub updated_at: String,
}

impl NationRecord {
    pub fn full_title(&self) -> String {
        format!("{} {}", self.pretitle, self.name)
    }

    pub fn stat(&self, id: &str) -> i64 {
        *self.stats.get(id).unwrap_or(&500)
    }

    /// Strict ATProto record payload for `net.simclusterstates.nation` (rkey = "self").
    /// Uses exclusively integer numeric fields so DAG-CBOR encoding on any PDS always succeeds.
    pub fn to_atproto_payload(&self) -> serde_json::Value {
        serde_json::json!({
            "$type": "net.simclusterstates.nation",
            "name": self.name,
            "pretitle": self.pretitle,
            "motto": self.motto,
            "currency": self.currency,
            "animal": self.animal,
            "capital": self.capital,
            "leader": self.leader,
            "religion": self.religion,
            "region": self.region,
            "classification": self.classification,
            "population": self.population,
            "issuesAnswered": self.issues_answered,
            "flag": self.flag,
            "stats": self.stats,
            "policies": self.policies,
            "recentHeadlines": self.recent_headlines,
            "createdAt": self.created_at,
            "updatedAt": self.updated_at,
        })
    }

    pub fn pdsls_url(&self) -> Option<String> {
        if self.at_uri.starts_with("at://") {
            Some(format!("https://pdsls.dev/{}", self.at_uri))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveIssueRow {
    pub did: String,
    pub issue_id: String,
    pub seed: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DecisionRow {
    pub id: i64,
    pub did: String,
    pub issue_id: String,
    pub issue_title: String,
    pub option_id: String,
    pub advisor: String,
    pub headline: String,
    pub deltas: BTreeMap<String, i64>,
    pub at_uri: Option<String>,
    pub created_at: String,
}

pub struct Db {
    conn: Mutex<Connection>,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self, rusqlite::Error> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS oauth_client_keys (
                kid TEXT PRIMARY KEY,
                jwk_private TEXT NOT NULL,
                active INTEGER NOT NULL DEFAULT 1,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS oauth_states (
                state TEXT PRIMARY KEY,
                pkce_verifier TEXT NOT NULL,
                dpop_jwk TEXT NOT NULL,
                did TEXT,
                handle TEXT,
                pds_url TEXT NOT NULL,
                auth_server TEXT NOT NULL,
                token_endpoint TEXT NOT NULL,
                issuer TEXT NOT NULL,
                dpop_nonce TEXT,
                client_key_kid TEXT,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS sessions (
                session_id TEXT PRIMARY KEY,
                did TEXT NOT NULL,
                handle TEXT NOT NULL,
                pds_url TEXT NOT NULL,
                auth_server TEXT NOT NULL,
                issuer TEXT NOT NULL DEFAULT '',
                token_endpoint TEXT NOT NULL,
                access_token TEXT NOT NULL,
                refresh_token TEXT,
                dpop_jwk TEXT NOT NULL,
                auth_dpop_nonce TEXT,
                pds_dpop_nonce TEXT,
                client_key_kid TEXT,
                expires_at INTEGER NOT NULL,
                created_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS nations (
                did TEXT PRIMARY KEY,
                handle TEXT NOT NULL,
                pds_url TEXT NOT NULL,
                at_uri TEXT NOT NULL,
                cid TEXT,
                name TEXT NOT NULL,
                pretitle TEXT NOT NULL,
                motto TEXT NOT NULL,
                currency TEXT NOT NULL,
                animal TEXT NOT NULL,
                capital TEXT NOT NULL,
                leader TEXT NOT NULL,
                religion TEXT NOT NULL,
                region TEXT NOT NULL,
                classification TEXT NOT NULL,
                population INTEGER NOT NULL,
                issues_answered INTEGER NOT NULL DEFAULT 0,
                flag_json TEXT NOT NULL,
                stats_json TEXT NOT NULL,
                policies_json TEXT NOT NULL DEFAULT '[]',
                headlines_json TEXT NOT NULL,
                is_demo INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS active_issues (
                did TEXT NOT NULL,
                issue_id TEXT NOT NULL,
                seed INTEGER NOT NULL,
                created_at TEXT NOT NULL,
                PRIMARY KEY (did, issue_id)
            );

            CREATE TABLE IF NOT EXISTS issue_schedules (
                did TEXT PRIMARY KEY,
                last_granted_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS decisions (
                id INTEGER PRIMARY KEY AUTOINCREMENT,
                did TEXT NOT NULL,
                issue_id TEXT NOT NULL,
                issue_title TEXT NOT NULL,
                option_id TEXT NOT NULL,
                advisor TEXT NOT NULL,
                headline TEXT NOT NULL,
                deltas_json TEXT NOT NULL,
                at_uri TEXT,
                created_at TEXT NOT NULL
            );

            CREATE INDEX IF NOT EXISTS idx_decisions_did ON decisions(did, id DESC);
            ",
        )?;
        // Seamless schema migrations for existing DB files
        let _ = conn.execute(
            "ALTER TABLE nations ADD COLUMN policies_json TEXT NOT NULL DEFAULT '[]'",
            [],
        );
        let _ = conn.execute("ALTER TABLE oauth_states ADD COLUMN client_key_kid TEXT", []);
        let _ = conn.execute(
            "ALTER TABLE sessions ADD COLUMN issuer TEXT NOT NULL DEFAULT ''",
            [],
        );
        let _ = conn.execute("ALTER TABLE sessions ADD COLUMN client_key_kid TEXT", []);
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn list_oauth_client_keys(&self) -> Result<Vec<OAuthClientKey>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT kid, jwk_private, active, created_at
             FROM oauth_client_keys ORDER BY active DESC, created_at DESC",
        )?;
        let rows = stmt.query_map([], |r| {
            let active: i64 = r.get(2)?;
            Ok(OAuthClientKey {
                kid: r.get(0)?,
                jwk_private: r.get(1)?,
                active: active != 0,
                created_at: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_active_oauth_client_key(&self) -> Result<Option<OAuthClientKey>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT kid, jwk_private, active, created_at
             FROM oauth_client_keys WHERE active = 1 ORDER BY created_at DESC LIMIT 1",
            [],
            |r| {
                let active: i64 = r.get(2)?;
                Ok(OAuthClientKey {
                    kid: r.get(0)?,
                    jwk_private: r.get(1)?,
                    active: active != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
    }

    pub fn get_oauth_client_key(&self, kid: &str) -> Result<Option<OAuthClientKey>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT kid, jwk_private, active, created_at
             FROM oauth_client_keys WHERE kid = ?1",
            params![kid],
            |r| {
                let active: i64 = r.get(2)?;
                Ok(OAuthClientKey {
                    kid: r.get(0)?,
                    jwk_private: r.get(1)?,
                    active: active != 0,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
    }

    pub fn insert_oauth_client_key(&self, key: &OAuthClientKey) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO oauth_client_keys (kid, jwk_private, active, created_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![
                key.kid,
                key.jwk_private,
                if key.active { 1 } else { 0 },
                key.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn save_oauth_state(&self, st: &PendingOAuthState) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        // Clean stale states older than 10 minutes
        let cutoff = st.created_at - 600;
        let _ = conn.execute("DELETE FROM oauth_states WHERE created_at < ?1", params![cutoff]);
        conn.execute(
            "INSERT OR REPLACE INTO oauth_states
             (state, pkce_verifier, dpop_jwk, did, handle, pds_url, auth_server, token_endpoint, issuer, dpop_nonce, client_key_kid, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                st.state,
                st.pkce_verifier,
                st.dpop_jwk,
                st.did,
                st.handle,
                st.pds_url,
                st.auth_server,
                st.token_endpoint,
                st.issuer,
                st.dpop_nonce,
                st.client_key_kid,
                st.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn take_oauth_state(&self, state: &str) -> Result<Option<PendingOAuthState>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT state, pkce_verifier, dpop_jwk, did, handle, pds_url, auth_server, token_endpoint, issuer, dpop_nonce, client_key_kid, created_at
                 FROM oauth_states WHERE state = ?1",
                params![state],
                |r| {
                    Ok(PendingOAuthState {
                        state: r.get(0)?,
                        pkce_verifier: r.get(1)?,
                        dpop_jwk: r.get(2)?,
                        did: r.get(3)?,
                        handle: r.get(4)?,
                        pds_url: r.get(5)?,
                        auth_server: r.get(6)?,
                        token_endpoint: r.get(7)?,
                        issuer: r.get(8)?,
                        dpop_nonce: r.get(9)?,
                        client_key_kid: r.get(10)?,
                        created_at: r.get(11)?,
                    })
                },
            )
            .optional()?;
        if row.is_some() {
            conn.execute("DELETE FROM oauth_states WHERE state = ?1", params![state])?;
        }
        Ok(row)
    }

    pub fn save_session(&self, s: &Session) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        // Periodically prune sessions older than 30 days
        let stale_cutoff = chrono::Utc::now().timestamp() - 30 * 86_400;
        let _ = conn.execute("DELETE FROM sessions WHERE created_at < ?1", params![stale_cutoff]);
        conn.execute(
            "INSERT OR REPLACE INTO sessions
             (session_id, did, handle, pds_url, auth_server, issuer, token_endpoint, access_token, refresh_token, dpop_jwk, auth_dpop_nonce, pds_dpop_nonce, client_key_kid, expires_at, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                s.session_id,
                s.did,
                s.handle,
                s.pds_url,
                s.auth_server,
                s.issuer,
                s.token_endpoint,
                s.access_token,
                s.refresh_token,
                s.dpop_jwk,
                s.auth_dpop_nonce,
                s.pds_dpop_nonce,
                s.client_key_kid,
                s.expires_at,
                s.created_at,
            ],
        )?;
        Ok(())
    }

    pub fn get_session(&self, session_id: &str) -> Result<Option<Session>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let row = conn
            .query_row(
                "SELECT session_id, did, handle, pds_url, auth_server, issuer, token_endpoint, access_token, refresh_token, dpop_jwk, auth_dpop_nonce, pds_dpop_nonce, client_key_kid, expires_at, created_at
                 FROM sessions WHERE session_id = ?1",
                params![session_id],
                |r| {
                    let auth_server: String = r.get(4)?;
                    let raw_issuer: String = r.get(5)?;
                    let issuer = if raw_issuer.is_empty() {
                        auth_server.clone()
                    } else {
                        raw_issuer
                    };
                    Ok(Session {
                        session_id: r.get(0)?,
                        did: r.get(1)?,
                        handle: r.get(2)?,
                        pds_url: r.get(3)?,
                        auth_server,
                        issuer,
                        token_endpoint: r.get(6)?,
                        access_token: r.get(7)?,
                        refresh_token: r.get(8)?,
                        dpop_jwk: r.get(9)?,
                        auth_dpop_nonce: r.get(10)?,
                        pds_dpop_nonce: r.get(11)?,
                        client_key_kid: r.get(12)?,
                        expires_at: r.get(13)?,
                        created_at: r.get(14)?,
                    })
                },
            )
            .optional()?;
        if let Some(ref s) = row {
            let max_age = 30 * 86_400;
            if chrono::Utc::now().timestamp() - s.created_at > max_age {
                let _ = conn.execute(
                    "DELETE FROM sessions WHERE session_id = ?1",
                    params![session_id],
                );
                return Ok(None);
            }
        }
        Ok(row)
    }

    pub fn delete_session(&self, session_id: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM sessions WHERE session_id = ?1", params![session_id])?;
        Ok(())
    }

    pub fn upsert_nation(&self, n: &NationRecord) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let flag_json = serde_json::to_string(&n.flag).unwrap_or_else(|_| "{}".to_string());
        let stats_json = serde_json::to_string(&n.stats).unwrap_or_else(|_| "{}".to_string());
        let policies_json = serde_json::to_string(&n.policies).unwrap_or_else(|_| "[]".to_string());
        let headlines_json =
            serde_json::to_string(&n.recent_headlines).unwrap_or_else(|_| "[]".to_string());

        conn.execute(
            "INSERT OR REPLACE INTO nations
             (did, handle, pds_url, at_uri, cid, name, pretitle, motto, currency, animal, capital, leader, religion, region, classification, population, issues_answered, flag_json, stats_json, policies_json, headlines_json, is_demo, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
            params![
                n.did,
                n.handle,
                n.pds_url,
                n.at_uri,
                n.cid,
                n.name,
                n.pretitle,
                n.motto,
                n.currency,
                n.animal,
                n.capital,
                n.leader,
                n.religion,
                n.region,
                n.classification,
                n.population,
                n.issues_answered,
                flag_json,
                stats_json,
                policies_json,
                headlines_json,
                if n.is_demo { 1 } else { 0 },
                n.created_at,
                n.updated_at,
            ],
        )?;
        Ok(())
    }

    fn row_to_nation(r: &rusqlite::Row<'_>) -> Result<NationRecord, rusqlite::Error> {
        let flag_json: String = r.get(17)?;
        let stats_json: String = r.get(18)?;
        let policies_json: String = r.get(19)?;
        let headlines_json: String = r.get(20)?;
        let is_demo: i64 = r.get(21)?;
        Ok(NationRecord {
            did: r.get(0)?,
            handle: r.get(1)?,
            pds_url: r.get(2)?,
            at_uri: r.get(3)?,
            cid: r.get(4)?,
            name: r.get(5)?,
            pretitle: r.get(6)?,
            motto: r.get(7)?,
            currency: r.get(8)?,
            animal: r.get(9)?,
            capital: r.get(10)?,
            leader: r.get(11)?,
            religion: r.get(12)?,
            region: r.get(13)?,
            classification: r.get(14)?,
            population: r.get(15)?,
            issues_answered: r.get(16)?,
            flag: serde_json::from_str(&flag_json).unwrap_or_default(),
            stats: serde_json::from_str(&stats_json).unwrap_or_default(),
            policies: serde_json::from_str(&policies_json).unwrap_or_default(),
            recent_headlines: serde_json::from_str(&headlines_json).unwrap_or_default(),
            is_demo: is_demo != 0,
            created_at: r.get(22)?,
            updated_at: r.get(23)?,
        })
    }

    pub fn get_nation(&self, did: &str) -> Result<Option<NationRecord>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT did, handle, pds_url, at_uri, cid, name, pretitle, motto, currency, animal, capital, leader, religion, region, classification, population, issues_answered, flag_json, stats_json, policies_json, headlines_json, is_demo, created_at, updated_at
             FROM nations WHERE did = ?1",
            params![did],
            Self::row_to_nation,
        )
        .optional()
    }

    pub fn list_nations(&self) -> Result<Vec<NationRecord>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT did, handle, pds_url, at_uri, cid, name, pretitle, motto, currency, animal, capital, leader, religion, region, classification, population, issues_answered, flag_json, stats_json, policies_json, headlines_json, is_demo, created_at, updated_at
             FROM nations ORDER BY is_demo ASC, updated_at DESC",
        )?;
        let rows = stmt.query_map([], Self::row_to_nation)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_issue_schedule(&self, did: &str) -> Result<Option<i64>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT last_granted_at FROM issue_schedules WHERE did = ?1",
            params![did],
            |r| r.get(0),
        )
        .optional()
    }

    pub fn set_issue_schedule(&self, did: &str, last_granted_at: i64) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR REPLACE INTO issue_schedules (did, last_granted_at) VALUES (?1, ?2)",
            params![did, last_granted_at],
        )?;
        Ok(())
    }

    pub fn count_nations(&self) -> Result<usize, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let c: i64 = conn.query_row("SELECT COUNT(*) FROM nations", [], |r| r.get(0))?;
        Ok(c as usize)
    }

    pub fn list_active_issues(&self, did: &str) -> Result<Vec<ActiveIssueRow>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT did, issue_id, seed, created_at FROM active_issues WHERE did = ?1 ORDER BY created_at ASC",
        )?;
        let rows = stmt.query_map(params![did], |r| {
            let seed_i64: i64 = r.get(2)?;
            Ok(ActiveIssueRow {
                did: r.get(0)?,
                issue_id: r.get(1)?,
                seed: seed_i64 as u64,
                created_at: r.get(3)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn get_active_issue(
        &self,
        did: &str,
        issue_id: &str,
    ) -> Result<Option<ActiveIssueRow>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.query_row(
            "SELECT did, issue_id, seed, created_at FROM active_issues WHERE did = ?1 AND issue_id = ?2",
            params![did, issue_id],
            |r| {
                let seed_i64: i64 = r.get(2)?;
                Ok(ActiveIssueRow {
                    did: r.get(0)?,
                    issue_id: r.get(1)?,
                    seed: seed_i64 as u64,
                    created_at: r.get(3)?,
                })
            },
        )
        .optional()
    }

    pub fn add_active_issue(&self, row: &ActiveIssueRow) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT OR IGNORE INTO active_issues (did, issue_id, seed, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![row.did, row.issue_id, row.seed as i64, row.created_at],
        )?;
        Ok(())
    }

    pub fn remove_active_issue(&self, did: &str, issue_id: &str) -> Result<(), rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "DELETE FROM active_issues WHERE did = ?1 AND issue_id = ?2",
            params![did, issue_id],
        )?;
        Ok(())
    }

    pub fn list_answered_issue_ids(&self, did: &str) -> Result<Vec<String>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare("SELECT DISTINCT issue_id FROM decisions WHERE did = ?1")?;
        let rows = stmt.query_map(params![did], |r| r.get(0))?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }

    pub fn record_decision(
        &self,
        did: &str,
        issue_id: &str,
        issue_title: &str,
        option_id: &str,
        advisor: &str,
        headline: &str,
        deltas: &BTreeMap<String, i64>,
        at_uri: Option<&str>,
        created_at: &str,
    ) -> Result<i64, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let deltas_json = serde_json::to_string(deltas).unwrap_or_else(|_| "{}".to_string());
        conn.execute(
            "INSERT INTO decisions (did, issue_id, issue_title, option_id, advisor, headline, deltas_json, at_uri, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                did,
                issue_id,
                issue_title,
                option_id,
                advisor,
                headline,
                deltas_json,
                at_uri,
                created_at
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn list_decisions(&self, did: &str, limit: usize) -> Result<Vec<DecisionRow>, rusqlite::Error> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, did, issue_id, issue_title, option_id, advisor, headline, deltas_json, at_uri, created_at
             FROM decisions WHERE did = ?1 ORDER BY id DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![did, limit as i64], |r| {
            let deltas_json: String = r.get(7)?;
            Ok(DecisionRow {
                id: r.get(0)?,
                did: r.get(1)?,
                issue_id: r.get(2)?,
                issue_title: r.get(3)?,
                option_id: r.get(4)?,
                advisor: r.get(5)?,
                headline: r.get(6)?,
                deltas: serde_json::from_str(&deltas_json).unwrap_or_default(),
                at_uri: r.get(8)?,
                created_at: r.get(9)?,
            })
        })?;
        let mut out = Vec::new();
        for r in rows {
            out.push(r?);
        }
        Ok(out)
    }
}
