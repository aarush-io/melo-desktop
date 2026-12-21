use melo_models::Settings;
use rusqlite::params;
use serde_json::{Map, Value};
use tracing::warn;

use crate::{Database, Result};

impl Database {
    /// Loads the settings, using defaults for anything missing or unreadable.
    pub fn settings(&self) -> Result<Settings> {
        let mut stmt = self.conn.prepare("SELECT key, value FROM settings")?;
        let rows = stmt.query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?;

        let mut merged = match serde_json::to_value(Settings::default())? {
            Value::Object(map) => map,
            _ => Map::new(),
        };
        let mut seen_style = false;
        let mut legacy_surface = None;
        for row in rows {
            let (key, raw) = row?;
            if key == "style" {
                seen_style = true;
            }
            if key == "surface_style" {
                legacy_surface = serde_json::from_str::<String>(&raw).ok();
            }
            if !merged.contains_key(&key) {
                // A field from another build; keep it in the table, ignore it here.
                continue;
            }
            let Ok(value) = serde_json::from_str::<Value>(&raw) else {
                warn!(%key, "ignoring a setting that is not valid JSON");
                continue;
            };
            // Apply each field on its own so one bad value can't reset the rest.
            let mut candidate = merged.clone();
            candidate.insert(key.clone(), value);
            if serde_json::from_value::<Settings>(Value::Object(candidate.clone())).is_ok() {
                merged = candidate;
            } else {
                warn!(%key, "ignoring a setting with an unexpected value");
            }
        }
        if !seen_style {
            migrate_surface_style(&mut merged, legacy_surface.as_deref());
        }
        Ok(serde_json::from_value(Value::Object(merged))?)
    }

    /// Saves every field of `settings` in one transaction.
    pub fn save_settings(&mut self, settings: &Settings) -> Result<()> {
        let Value::Object(map) = serde_json::to_value(settings)? else {
            unreachable!("Settings always serializes to an object");
        };
        let tx = self.conn.transaction()?;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, unixepoch())
                 ON CONFLICT(key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            )?;
            for (key, value) in map {
                stmt.execute(params![key, value.to_string()])?;
            }
        }
        tx.commit()?;
        Ok(())
    }
}

/// Before styles, "Look" was Solid, Glass or Frost. Glass and Frost became the Liquid Glass
/// style (thin or milky); Solid became Melo's own style. Only runs until the first save with
/// a `style` in it, and leaves the old row where it is for an older build.
fn migrate_surface_style(settings: &mut Map<String, Value>, legacy: Option<&str>) {
    match legacy {
        Some("glass") => {
            settings.insert("style".into(), Value::from("liquid_glass"));
        }
        Some("frost") => {
            settings.insert("style".into(), Value::from("liquid_glass"));
            settings.insert("glass_frosted".into(), Value::from(true));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use melo_models::{StreamQuality, Theme};

    use super::*;

    #[test]
    fn a_new_database_returns_defaults() {
        let db = Database::open_in_memory().unwrap();
        assert_eq!(db.settings().unwrap(), Settings::default());
    }

    #[test]
    fn saved_settings_load_back() {
        let mut db = Database::open_in_memory().unwrap();
        let settings = Settings {
            theme: Theme::Black,
            stream_quality: StreamQuality::Low,
            close_to_tray: true,
            language: Some("fr".into()),
            ..Settings::default()
        };
        db.save_settings(&settings).unwrap();
        assert_eq!(db.settings().unwrap(), settings);
    }

    #[test]
    fn a_bad_value_only_resets_its_own_field() {
        let mut db = Database::open_in_memory().unwrap();
        db.save_settings(&Settings {
            theme: Theme::Dark,
            ..Settings::default()
        })
        .unwrap();
        db.conn
            .execute(
                "UPDATE settings SET value = '\"purple\"' WHERE key = 'stream_quality'",
                [],
            )
            .unwrap();
        db.conn
            .execute(
                "UPDATE settings SET value = 'not json' WHERE key = 'close_to_tray'",
                [],
            )
            .unwrap();
        let loaded = db.settings().unwrap();
        assert_eq!(loaded.theme, Theme::Dark);
        assert_eq!(loaded.stream_quality, StreamQuality::High);
        assert!(!loaded.close_to_tray);
    }

    #[test]
    fn unknown_keys_are_kept() {
        let mut db = Database::open_in_memory().unwrap();
        db.conn
            .execute(
                "INSERT INTO settings (key, value) VALUES ('from_the_future', 'true')",
                [],
            )
            .unwrap();
        db.save_settings(&Settings::default()).unwrap();
        let kept: i64 = db
            .conn
            .query_row(
                "SELECT COUNT(*) FROM settings WHERE key = 'from_the_future'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(kept, 1);
    }

    fn put(db: &Database, key: &str, value: &str) {
        db.conn
            .execute(
                "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, 0)",
                params![key, value],
            )
            .unwrap();
    }

    #[test]
    fn an_old_glass_look_becomes_the_clear_liquid_glass_style() {
        let db = Database::open_in_memory().unwrap();
        put(&db, "surface_style", "\"glass\"");
        let s = db.settings().unwrap();
        assert_eq!(s.style, melo_models::Style::LiquidGlass);
        assert!(!s.glass_frosted);
    }

    #[test]
    fn an_old_frost_look_becomes_the_frosted_liquid_glass_style() {
        let db = Database::open_in_memory().unwrap();
        put(&db, "surface_style", "\"frost\"");
        let s = db.settings().unwrap();
        assert_eq!(s.style, melo_models::Style::LiquidGlass);
        assert!(s.glass_frosted);
    }

    #[test]
    fn an_old_solid_look_stays_melo() {
        let db = Database::open_in_memory().unwrap();
        put(&db, "surface_style", "\"solid\"");
        assert_eq!(db.settings().unwrap().style, melo_models::Style::Melo);
    }

    #[test]
    fn a_saved_style_wins_over_the_old_look() {
        let mut db = Database::open_in_memory().unwrap();
        put(&db, "surface_style", "\"frost\"");
        db.save_settings(&Settings::default()).unwrap();
        let s = db.settings().unwrap();
        assert_eq!(s.style, melo_models::Style::Melo);
        assert!(!s.glass_frosted);
    }

    #[test]
    fn the_dot_style_is_stored_by_name() {
        let db = Database::open_in_memory().unwrap();
        put(&db, "style", "\"dot\"");
        assert_eq!(db.settings().unwrap().style, melo_models::Style::Dot);
        let json = serde_json::to_value(db.settings().unwrap()).unwrap();
        assert_eq!(json["style"], "dot");
    }
}
