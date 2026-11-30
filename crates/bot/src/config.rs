/// Bot settings, read from the environment (and `.env` if present).
#[derive(Clone)]
#[allow(dead_code)] // fields are used once the Discord client lands (Task 4)
pub struct Config {
    pub discord_token: String,
    pub guild_id: u64,
    pub dj_role_id: Option<u64>,
    /// (client id, client secret); `None` disables Spotify links.
    pub spotify: Option<(String, String)>,
    pub database_path: String,
}

impl std::fmt::Debug for Config {
    // never print secrets
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("guild_id", &self.guild_id)
            .field("dj_role_id", &self.dj_role_id)
            .field("spotify", &self.spotify.is_some())
            .field("database_path", &self.database_path)
            .finish_non_exhaustive()
    }
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let _ = dotenvy::dotenv();
        Self::from_vars(|k| std::env::var(k).ok())
    }

    pub fn from_vars(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let var = |k: &str| {
            get(k)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let required = |k: &str| var(k).ok_or_else(|| format!("{k} belum diisi (lihat README)"));
        let id = |k: &str, v: String| {
            v.parse::<u64>()
                .map_err(|_| format!("{k} harus berupa angka ID Discord, bukan {v:?}"))
        };

        let discord_token = required("DISCORD_TOKEN")?;
        let guild_id = id("GUILD_ID", required("GUILD_ID")?)?;
        let dj_role_id = var("DJ_ROLE_ID").map(|v| id("DJ_ROLE_ID", v)).transpose()?;
        let spotify = var("SPOTIFY_CLIENT_ID").zip(var("SPOTIFY_CLIENT_SECRET"));
        let database_path = var("DATABASE_PATH").unwrap_or_else(|| "rustcord.db".into());
        Ok(Config {
            discord_token,
            guild_id,
            dj_role_id,
            spotify,
            database_path,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg(pairs: &[(&str, &str)]) -> Result<Config, String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        Config::from_vars(|k| m.get(k).cloned())
    }

    #[test]
    fn config_requires_token_and_guild() {
        assert!(
            cfg(&[("GUILD_ID", "1")])
                .unwrap_err()
                .contains("DISCORD_TOKEN")
        );
        assert!(
            cfg(&[("DISCORD_TOKEN", "t")])
                .unwrap_err()
                .contains("GUILD_ID")
        );
        assert!(cfg(&[("DISCORD_TOKEN", " "), ("GUILD_ID", "1")]).is_err());
    }

    #[test]
    fn config_rejects_bad_guild_id() {
        let e = cfg(&[("DISCORD_TOKEN", "t"), ("GUILD_ID", "abc")]).unwrap_err();
        assert!(e.contains("GUILD_ID"));
    }

    #[test]
    fn config_defaults() {
        let c = cfg(&[
            ("DISCORD_TOKEN", "secret-token"),
            ("GUILD_ID", "42"),
            ("SPOTIFY_CLIENT_ID", "x"),
        ])
        .unwrap();
        assert_eq!(c.guild_id, 42);
        assert_eq!(c.database_path, "rustcord.db");
        assert!(c.spotify.is_none(), "needs both id and secret");
        assert!(c.dj_role_id.is_none());
        assert!(!format!("{c:?}").contains("secret-token"));
    }
}
