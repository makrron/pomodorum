//! Modelos puros, normalización de dominios, packs predefinidos y perfiles por categoría del bloqueador.

use serde::{Deserialize, Serialize};

use crate::{BlockRule, CategoryId};

/// Paquete predefinido de sitios web bloqueables en 1 clic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BlockPack {
    pub id: String,
    pub name_es: String,
    pub name_en: String,
    pub description_es: String,
    pub description_en: String,
    pub domains: Vec<String>,
}

/// Aplicación instalada o en ejecución descubierta por la plataforma para el App Picker visual.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DiscoveredApp {
    pub display_name: String,
    pub process_name: String,
    pub identifier: String,
    pub is_running: bool,
}

/// Especificación estructurada de una regla web (dominio, ruta opcional y si es lista blanca).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebsiteRuleSpec {
    pub host: String,
    pub path_prefix: Option<String>,
    pub allow: bool,
}

/// Resultado puro de evaluar una URL frente a reglas de bloqueo y listas blancas.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WebMatchResult {
    pub blocked: bool,
    pub matched_rule: Option<WebsiteRuleSpec>,
}

/// Resumen compacto de sincronización expuesto a la extensión WebExtension MV3.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionSyncSummary {
    pub mode: String,
    pub device_name: String,
    pub e2ee_enabled: bool,
    pub auto_sync_enabled: bool,
    pub pending_outbox_count: u64,
    pub last_sync_at_ms: Option<i64>,
    pub last_error: Option<String>,
    pub syncing: bool,
}

/// Resumen compacto del progreso diario de enfoque para la extensión WebExtension MV3.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionTodaySummary {
    pub completed_focus_sessions: u32,
    pub total_focus_mins: u64,
    pub daily_goal_sessions: u8,
}

/// Estado operativo del bloqueador expuesto por el bridge local a la extensión WebExtension MV3.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionBlockerState {
    pub active: bool,
    pub phase: String,
    pub intention: String,
    pub category_name: Option<String>,
    pub remaining_ms: u64,
    pub formatted_remaining: String,
    pub rules: Vec<WebsiteRuleSpec>,
    pub server_time_ms: i64,
    #[serde(default)]
    pub blocked_rules_count: u32,
    #[serde(default)]
    pub today: Option<ExtensionTodaySummary>,
    #[serde(default)]
    pub sync: Option<ExtensionSyncSummary>,
}

/// Estado del servidor bridge HTTP local (`127.0.0.1`) para emparejar y diagnosticar la extensión.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExtensionBridgeStatus {
    pub running: bool,
    pub port: Option<u16>,
    pub token: Option<String>,
    pub pairing_uri: Option<String>,
    pub last_heartbeat_ms: Option<i64>,
}

/// Normaliza un patrón de sitio web a un dominio seguro o `None` si es inválido o protegido.
pub fn normalize_domain(pattern: &str) -> Option<String> {
    let trimmed = pattern.trim().to_ascii_lowercase();
    let without_scheme = trimmed
        .strip_prefix("https://")
        .or_else(|| trimmed.strip_prefix("http://"))
        .unwrap_or(&trimmed);
    let host_port = without_scheme.split(['/', '?', '#']).next()?.trim();
    let host = host_port
        .split(':')
        .next()?
        .trim_start_matches("*.")
        .trim_end_matches('.');

    if host.is_empty()
        || !host.contains('.')
        || host.len() > 253
        || host
            .chars()
            .any(|c| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
    {
        return None;
    }

    if host == "localhost" || host == "127.0.0.1" || host.ends_with(".local") {
        return None;
    }

    Some(host.to_string())
}

/// Normaliza un dominio y expande alias conocidos manteniendo el orden y sin duplicados.
pub fn expand_website_domains(pattern: &str) -> Vec<String> {
    let Some(base) = normalize_domain(pattern) else {
        return Vec::new();
    };
    let mut out = vec![base.clone()];
    let bare = base.strip_prefix("www.").unwrap_or(&base);
    let aliases: &[&str] = match bare {
        "x.com" => &["twitter.com"],
        "twitter.com" => &["x.com"],
        "youtube.com" => &["youtu.be"],
        "youtu.be" => &["youtube.com"],
        "reddit.com" => &["old.reddit.com"],
        "old.reddit.com" => &["reddit.com"],
        _ => &[],
    };
    for alias in aliases {
        let alias_str = (*alias).to_string();
        if !out.contains(&alias_str) {
            out.push(alias_str);
        }
    }
    out
}

/// Parsea una regla web admitiendo rutas (`/shorts`) y listas blancas (`!` o `allow:`).
pub fn parse_website_rule(pattern: &str) -> Option<WebsiteRuleSpec> {
    let trimmed = pattern.trim();
    if trimmed.is_empty() {
        return None;
    }

    let lower = trimmed.to_ascii_lowercase();
    let (allow, rest) = if let Some(after_bang) = lower.strip_prefix('!') {
        (true, after_bang.trim())
    } else if let Some(after_allow) = lower.strip_prefix("allow:") {
        (true, after_allow.trim())
    } else {
        (false, lower.as_str())
    };

    let without_scheme = rest
        .strip_prefix("https://")
        .or_else(|| rest.strip_prefix("http://"))
        .unwrap_or(rest);

    let without_qf = without_scheme.split(['?', '#']).next()?.trim();
    let (host_port, raw_path) = match without_qf.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (without_qf, None),
    };

    let host = normalize_domain(host_port)?;
    let path_prefix = raw_path
        .map(|p| p.trim().trim_matches('/'))
        .filter(|p| !p.is_empty())
        .map(|p| format!("/{p}"));

    Some(WebsiteRuleSpec {
        host,
        path_prefix,
        allow,
    })
}

/// Parsea una regla web y expande alias conocidos cuando bloquea un dominio completo.
pub fn expand_website_rule_specs(pattern: &str) -> Vec<WebsiteRuleSpec> {
    let Some(spec) = parse_website_rule(pattern) else {
        return Vec::new();
    };
    if !spec.allow && spec.path_prefix.is_none() {
        expand_website_domains(&spec.host)
            .into_iter()
            .map(|host| WebsiteRuleSpec {
                host,
                path_prefix: None,
                allow: false,
            })
            .collect()
    } else {
        vec![spec]
    }
}

fn host_matches(url_host: &str, rule_host: &str) -> bool {
    if url_host == rule_host || url_host.ends_with(&format!(".{rule_host}")) {
        return true;
    }
    if let Some(bare) = rule_host.strip_prefix("www.") {
        return url_host == bare;
    }
    false
}

fn path_matches(url_path: &str, prefix: Option<&str>) -> bool {
    let Some(p) = prefix else {
        return true;
    };
    url_path == p || url_path.starts_with(&format!("{p}/"))
}

/// Evalúa una URL HTTP/HTTPS frente a allowlists y reglas de bloqueo.
pub fn evaluate_url_against_specs(url: &str, rules: &[WebsiteRuleSpec]) -> WebMatchResult {
    let lower = url.trim().to_ascii_lowercase();
    let Some(without_scheme) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    else {
        return WebMatchResult {
            blocked: false,
            matched_rule: None,
        };
    };

    let without_qf = without_scheme.split(['?', '#']).next().unwrap_or("");
    let (host_port, raw_path) = match without_qf.split_once('/') {
        Some((h, p)) => (h, Some(p)),
        None => (without_qf, None),
    };
    let host_clean = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .trim_end_matches('.');
    if host_clean.is_empty()
        || host_clean == "localhost"
        || host_clean == "127.0.0.1"
        || host_clean.ends_with(".local")
    {
        return WebMatchResult {
            blocked: false,
            matched_rule: None,
        };
    }

    let url_path = match raw_path {
        Some(p) => {
            let trimmed = p.trim_end_matches('/');
            if trimmed.is_empty() {
                "/".to_string()
            } else {
                format!("/{trimmed}")
            }
        }
        None => "/".to_string(),
    };

    // 1. Listas blancas explícitas prevalecen sobre reglas de bloqueo
    if let Some(allow_rule) = rules.iter().find(|r| {
        r.allow
            && host_matches(host_clean, &r.host)
            && path_matches(&url_path, r.path_prefix.as_deref())
    }) {
        return WebMatchResult {
            blocked: false,
            matched_rule: Some(allow_rule.clone()),
        };
    }

    // 2. Reglas de bloqueo por dominio o ruta
    if let Some(block_rule) = rules.iter().find(|r| {
        !r.allow
            && host_matches(host_clean, &r.host)
            && path_matches(&url_path, r.path_prefix.as_deref())
    }) {
        return WebMatchResult {
            blocked: true,
            matched_rule: Some(block_rule.clone()),
        };
    }

    WebMatchResult {
        blocked: false,
        matched_rule: None,
    }
}

/// Devuelve los 4 packs predefinidos de bloqueo en 1 clic.
pub fn default_block_packs() -> Vec<BlockPack> {
    vec![
        BlockPack {
            id: "social".to_string(),
            name_es: "Redes Sociales".to_string(),
            name_en: "Social Media".to_string(),
            description_es: "Feeds sociales, microblogging y foros virales".to_string(),
            description_en: "Social feeds, microblogging, and viral forums".to_string(),
            domains: vec![
                "x.com".into(),
                "twitter.com".into(),
                "instagram.com".into(),
                "facebook.com".into(),
                "tiktok.com".into(),
                "threads.net".into(),
                "reddit.com".into(),
                "linkedin.com".into(),
            ],
        },
        BlockPack {
            id: "video".to_string(),
            name_es: "Video y Streaming".to_string(),
            name_en: "Video & Streaming".to_string(),
            description_es: "Plataformas de vídeo bajo demanda y directos".to_string(),
            description_en: "On-demand video and live streaming platforms".to_string(),
            domains: vec![
                "youtube.com".into(),
                "youtu.be".into(),
                "twitch.tv".into(),
                "netflix.com".into(),
                "primevideo.com".into(),
            ],
        },
        BlockPack {
            id: "news".to_string(),
            name_es: "Noticias y Agregadores".to_string(),
            name_en: "News & Aggregators".to_string(),
            description_es: "Portales de noticias y agregadores de enlaces".to_string(),
            description_en: "News portals and link aggregators".to_string(),
            domains: vec![
                "news.ycombinator.com".into(),
                "meneame.net".into(),
                "elpais.com".into(),
                "bbc.com".into(),
                "theverge.com".into(),
            ],
        },
        BlockPack {
            id: "messaging".to_string(),
            name_es: "Mensajería y Ocio".to_string(),
            name_en: "Messaging & Gaming".to_string(),
            description_es: "Chats web y plataformas de entretenimiento".to_string(),
            description_en: "Web chats and gaming storefronts".to_string(),
            domains: vec![
                "discord.com".into(),
                "web.whatsapp.com".into(),
                "web.telegram.org".into(),
                "store.steampowered.com".into(),
            ],
        },
    ]
}

/// Busca un pack predefinido por su identificador.
pub fn find_block_pack(id: &str) -> Option<BlockPack> {
    let target = id.trim().to_ascii_lowercase();
    default_block_packs().into_iter().find(|p| p.id == target)
}

/// Filtra las reglas activas aplicables al perfil de categoría actual (reglas globales + reglas de la categoría).
pub fn filter_rules_for_category(
    rules: &[BlockRule],
    active_category_id: Option<CategoryId>,
) -> Vec<&BlockRule> {
    rules
        .iter()
        .filter(|r| {
            r.enabled
                && r.deleted_at_ms.is_none()
                && (r.category_id.is_none() || r.category_id == active_category_id)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::{BlockRuleId, BlockRuleType};

    #[test]
    fn normalizes_domains_and_rejects_local_or_invalid() {
        assert_eq!(
            normalize_domain("https://www.youtube.com/watch?v=123").as_deref(),
            Some("www.youtube.com")
        );
        assert_eq!(normalize_domain("X.COM:443").as_deref(), Some("x.com"));
        assert_eq!(
            normalize_domain("*.reddit.com").as_deref(),
            Some("reddit.com")
        );
        assert_eq!(normalize_domain("localhost"), None);
        assert_eq!(normalize_domain("my-server.local"), None);
        assert_eq!(normalize_domain("invalid host!"), None);
    }

    #[test]
    fn expands_known_domain_aliases_without_duplicates() {
        assert_eq!(
            expand_website_domains("https://x.com/home"),
            vec!["x.com".to_string(), "twitter.com".to_string()]
        );
        assert_eq!(
            expand_website_domains("www.youtube.com"),
            vec!["www.youtube.com".to_string(), "youtu.be".to_string()]
        );
        assert_eq!(
            expand_website_domains("reddit.com"),
            vec!["reddit.com".to_string(), "old.reddit.com".to_string()]
        );
        assert_eq!(
            expand_website_domains("example.org"),
            vec!["example.org".to_string()]
        );
        assert!(expand_website_domains("localhost").is_empty());
    }

    #[test]
    fn default_packs_have_expected_ids_and_valid_domains() {
        let packs = default_block_packs();
        assert_eq!(packs.len(), 4);
        for id in ["social", "video", "news", "messaging"] {
            let pack = find_block_pack(id).expect("pack must exist");
            assert!(!pack.domains.is_empty());
            for domain in &pack.domains {
                assert!(
                    normalize_domain(domain).is_some(),
                    "invalid pack domain {domain}"
                );
            }
        }
        assert!(find_block_pack("unknown").is_none());
    }

    #[test]
    fn filters_global_and_matching_category_rules() {
        let cat_a = CategoryId(Uuid::now_v7());
        let cat_b = CategoryId(Uuid::now_v7());
        let mk =
            |pattern: &str, enabled: bool, deleted_at_ms: Option<i64>, category_id| BlockRule {
                id: BlockRuleId(Uuid::now_v7()),
                rule_type: BlockRuleType::Website,
                pattern: pattern.to_string(),
                enabled,
                category_id,
                created_at_ms: 0,
                updated_at_ms: 0,
                deleted_at_ms,
            };

        let rules = vec![
            mk("global.com", true, None, None),
            mk("cata.com", true, None, Some(cat_a)),
            mk("catb.com", true, None, Some(cat_b)),
            mk("disabled.com", false, None, None),
            mk("deleted.com", true, Some(10), Some(cat_a)),
        ];

        let for_none: Vec<&str> = filter_rules_for_category(&rules, None)
            .into_iter()
            .map(|r| r.pattern.as_str())
            .collect();
        assert_eq!(for_none, vec!["global.com"]);

        let for_a: Vec<&str> = filter_rules_for_category(&rules, Some(cat_a))
            .into_iter()
            .map(|r| r.pattern.as_str())
            .collect();
        assert_eq!(for_a, vec!["global.com", "cata.com"]);
    }

    #[test]
    fn parses_path_and_allow_website_rules_and_expands_aliases() {
        let shorts = parse_website_rule("https://youtube.com/Shorts/?feature=share").unwrap();
        assert_eq!(
            shorts,
            WebsiteRuleSpec {
                host: "youtube.com".into(),
                path_prefix: Some("/shorts".into()),
                allow: false,
            }
        );

        let allow_bang = parse_website_rule("!youtube.com/watch").unwrap();
        assert_eq!(
            allow_bang,
            WebsiteRuleSpec {
                host: "youtube.com".into(),
                path_prefix: Some("/watch".into()),
                allow: true,
            }
        );

        let allow_prefix = parse_website_rule("allow:docs.github.com").unwrap();
        assert!(allow_prefix.allow);
        assert_eq!(allow_prefix.host, "docs.github.com");

        let specs = expand_website_rule_specs("x.com");
        assert_eq!(specs.len(), 2);
        assert_eq!(
            expand_website_rule_specs("youtube.com/shorts"),
            vec![shorts]
        );
    }

    #[test]
    fn evaluates_urls_respecting_allowlists_path_boundaries_and_local_hosts() {
        let rules = vec![
            parse_website_rule("youtube.com/shorts").unwrap(),
            parse_website_rule("reddit.com").unwrap(),
            parse_website_rule("!reddit.com/r/rust").unwrap(),
        ];

        // Ruta exacta /shorts y subruta bloqueadas; /watch y /shortcuts permitidos
        assert!(
            evaluate_url_against_specs("https://www.youtube.com/shorts/abc123", &rules).blocked
        );
        assert!(!evaluate_url_against_specs("https://www.youtube.com/watch?v=1", &rules).blocked);
        assert!(!evaluate_url_against_specs("https://www.youtube.com/shortcuts", &rules).blocked);

        // Allowlist prevalece sobre bloqueo de dominio
        assert!(
            !evaluate_url_against_specs("https://old.reddit.com/r/rust/comments/1", &rules).blocked
        );
        let reddit_home = evaluate_url_against_specs("https://reddit.com/r/popular", &rules);
        assert!(reddit_home.blocked);

        // Hosts locales y esquemas no HTTP nunca se bloquean
        assert!(!evaluate_url_against_specs("http://127.0.0.1:47821/v1/state", &rules).blocked);
        assert!(!evaluate_url_against_specs("http://git.example.test:8443", &rules).blocked);
        assert!(!evaluate_url_against_specs("chrome://extensions", &rules).blocked);
    }
}
