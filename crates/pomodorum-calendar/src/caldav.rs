//! Cliente HTTP para feeds ICS/Webcal y servidores CalDAV (RFC 4791).

use jiff::Timestamp;
use pomodorum_domain::{
    BoxFuture, CalendarAccount, CalendarConnector, CalendarProviderKind, CalendarSubcalendar,
    DomainError, PullCalendarResult, Session, SystemCalendarInfo,
};
use reqwest::header::{CONTENT_TYPE, ETAG, IF_MATCH, IF_NONE_MATCH, LOCATION};
use reqwest::{redirect::Policy, Client, Method, StatusCode};

use crate::ics::{build_session_vevent, parse_ics_events};
use crate::system::SystemCalendarConnector;

fn is_local_url(url: &str) -> bool {
    let Some(rest) = url.split("://").nth(1) else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    let host = host_port
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    host == "localhost"
        || host == "127.0.0.1"
        || host.ends_with(".local")
        || host.starts_with("192.168.")
        || host.starts_with("10.")
}

/// Normaliza `webcal://` -> `https://` y valida esquemas permitidos (`https://`, o `http://` en red local).
pub fn normalize_calendar_url(raw: &str) -> Result<String, DomainError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(DomainError::Storage("URL de calendario vacía".to_string()));
    }
    let normalized = if let Some(rest) = trimmed.strip_prefix("webcal://") {
        format!("https://{rest}")
    } else {
        trimmed.to_string()
    };

    if normalized.starts_with("https://") {
        return Ok(normalized);
    }

    if normalized.starts_with("http://") {
        if is_local_url(&normalized) {
            return Ok(normalized);
        }
        return Err(DomainError::Storage(
            "Solo se permite HTTP sin TLS en hosts locales/LAN (.local, localhost, IP privada)"
                .to_string(),
        ));
    }

    Err(DomainError::Storage(
        "La URL del calendario debe usar https://, webcal:// o http:// local".to_string(),
    ))
}

fn format_caldav_utc(ms: i64) -> String {
    let ts = Timestamp::from_millisecond(ms).unwrap_or_else(|_| Timestamp::now());
    ts.strftime("%Y%m%dT%H%M%SZ").to_string()
}

fn unescape_xml(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];
        if let Some(semi_idx) = after_amp.find(';') {
            if semi_idx > 0 && semi_idx <= 12 {
                let entity = &after_amp[..semi_idx];
                let decoded = match entity {
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    "amp" => Some('&'),
                    _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                        u32::from_str_radix(&entity[2..], 16)
                            .ok()
                            .and_then(char::from_u32)
                    }
                    _ if entity.starts_with('#') => {
                        entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                    }
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    rest = &after_amp[semi_idx + 1..];
                    continue;
                }
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

/// Extrae el contenido de etiquetas XML ignorando prefijos de namespace (`<C:calendar-data>`, `<d:href>`, etc.).
fn extract_xml_tag_values(xml: &str, local_name: &str) -> Vec<String> {
    let mut results = Vec::new();
    let lower = xml.to_ascii_lowercase();
    let target = local_name.to_ascii_lowercase();
    let mut cursor = 0;

    while let Some(open_rel) = lower[cursor..].find('<') {
        let open_idx = cursor + open_rel;
        let Some(gt_rel) = lower[open_idx..].find('>') else {
            break;
        };
        let gt_idx = open_idx + gt_rel;
        let tag_header = &lower[open_idx + 1..gt_idx];
        if tag_header.starts_with('/') || tag_header.ends_with('/') || tag_header.starts_with('?') {
            cursor = gt_idx + 1;
            continue;
        }
        let tag_name = tag_header.split_whitespace().next().unwrap_or("");
        let tag_local = tag_name.rsplit(':').next().unwrap_or(tag_name);
        if tag_local != target {
            cursor = gt_idx + 1;
            continue;
        }

        let content_start = gt_idx + 1;
        let mut search_pos = content_start;
        let mut end_idx = None;
        while let Some(close_rel) = lower[search_pos..].find("</") {
            let close_start = search_pos + close_rel;
            let Some(close_gt_rel) = lower[close_start..].find('>') else {
                break;
            };
            let close_name = lower[close_start + 2..close_start + close_gt_rel].trim();
            let close_local = close_name.rsplit(':').next().unwrap_or(close_name);
            if close_local == target {
                end_idx = Some((close_start, close_start + close_gt_rel + 1));
                break;
            }
            search_pos = close_start + close_gt_rel + 1;
        }

        if let Some((body_end, next_cursor)) = end_idx {
            let raw_body = xml[content_start..body_end].trim();
            let body = if let Some(inner) = raw_body
                .strip_prefix("<![CDATA[")
                .and_then(|s| s.strip_suffix("]]>"))
            {
                inner.to_string()
            } else {
                unescape_xml(raw_body)
            };
            results.push(body);
            cursor = next_cursor;
        } else {
            break;
        }
    }

    results
}

fn origin_of(url: &str) -> String {
    if let Some((scheme, rest)) = url.split_once("://") {
        let host = rest.split('/').next().unwrap_or("");
        format!("{scheme}://{host}")
    } else {
        url.to_string()
    }
}

fn host_of(url: &str) -> String {
    url.split("://")
        .nth(1)
        .unwrap_or("")
        .split('/')
        .next()
        .unwrap_or("")
        .split(':')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
}

fn same_auth_scope(from_url: &str, to_url: &str) -> bool {
    if from_url.starts_with("https://") && to_url.starts_with("http://") {
        return false;
    }
    let a = host_of(from_url);
    let b = host_of(to_url);
    if a.is_empty() || b.is_empty() {
        return false;
    }
    if a == b {
        return true;
    }
    let parts_a: Vec<&str> = a.split('.').collect();
    let parts_b: Vec<&str> = b.split('.').collect();
    if parts_a.len() >= 2 && parts_b.len() >= 2 {
        let base_a = format!(
            "{}.{}",
            parts_a[parts_a.len() - 2],
            parts_a[parts_a.len() - 1]
        );
        let base_b = format!(
            "{}.{}",
            parts_b[parts_b.len() - 2],
            parts_b[parts_b.len() - 1]
        );
        return base_a == base_b;
    }
    false
}

fn is_ics_feed_url(url: &str) -> bool {
    let path = url.split('?').next().unwrap_or(url).to_ascii_lowercase();
    path.ends_with(".ics") || path.contains("/ical/")
}

fn is_google_host(url: &str) -> bool {
    let h = host_of(url);
    h == "calendar.google.com"
        || h == "google.com"
        || h.ends_with(".google.com")
        || h.ends_with(".googleusercontent.com")
}

fn contains_xml_element_named(xml_lower: &str, name: &str) -> bool {
    let mut cursor = 0;
    while let Some(rel) = xml_lower[cursor..].find('<') {
        let start = cursor + rel + 1;
        let rest = &xml_lower[start..];
        if rest.starts_with('/') || rest.starts_with('?') || rest.starts_with('!') {
            cursor = start;
            continue;
        }
        let tag_end = rest
            .find(['>', '/', ' ', '\t', '\r', '\n'])
            .unwrap_or(rest.len());
        let tag = &rest[..tag_end];
        let local = tag.rsplit(':').next().unwrap_or(tag);
        if local == name {
            return true;
        }
        cursor = start;
    }
    false
}

fn is_calendar_resourcetype(response_xml: &str) -> bool {
    let rtypes = extract_xml_tag_values(response_xml, "resourcetype");
    if rtypes.is_empty() {
        return false;
    }
    let joined = rtypes.join(" ").to_ascii_lowercase();
    if joined.contains("schedule-inbox")
        || joined.contains("schedule-outbox")
        || joined.contains("calendar-proxy")
    {
        return false;
    }
    contains_xml_element_named(&joined, "calendar")
}

fn supports_vevent(response_xml: &str) -> bool {
    let sets = extract_xml_tag_values(response_xml, "supported-calendar-component-set");
    if sets.is_empty() {
        return true;
    }
    let joined = sets.join(" ").to_ascii_lowercase();
    if joined.trim().is_empty() {
        return true;
    }
    joined.contains("name=\"vevent\"") || joined.contains("name='vevent'")
}

fn extract_href_inside(xml: &str, wrapper_tag: &str) -> Option<String> {
    for block in extract_xml_tag_values(xml, wrapper_tag) {
        if let Some(href) = extract_xml_tag_values(&block, "href")
            .into_iter()
            .find(|h| !h.trim().is_empty())
        {
            return Some(href.trim().to_string());
        }
    }
    None
}

fn resolve_href(base_url: &str, href: &str) -> String {
    if href.starts_with("http://") || href.starts_with("https://") {
        href.to_string()
    } else if href.starts_with('/') {
        format!("{}{}", origin_of(base_url), href)
    } else {
        format!("{}/{}", base_url.trim_end_matches('/'), href)
    }
}

fn caldav_collection_url(account: &CalendarAccount) -> Result<String, DomainError> {
    let base = normalize_calendar_url(&account.endpoint_url)?;
    match account.calendar_href.as_deref() {
        Some(href) if !href.trim().is_empty() => Ok(resolve_href(&base, href.trim())),
        _ => Ok(base),
    }
}

/// Conector HTTP para feeds ICS/Webcal y CalDAV.
#[derive(Clone, Debug)]
pub struct HttpCalendarConnector {
    client: Client,
    local_client: Client,
    caldav_client: Client,
    caldav_local_client: Client,
    system: SystemCalendarConnector,
}

impl Default for HttpCalendarConnector {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Debug)]
struct DiscoveredCalDavCollection {
    url: String,
    display_name: Option<String>,
    color_hex: Option<String>,
    supports_vevent: bool,
}

fn normalize_caldav_color(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    let hex = trimmed.strip_prefix('#')?;
    if (hex.len() == 6 || hex.len() == 8) && hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{}", hex[..6].to_ascii_uppercase()))
    } else {
        None
    }
}

fn pick_primary_write_collection(
    collections: &[DiscoveredCalDavCollection],
) -> Option<&DiscoveredCalDavCollection> {
    collections
        .iter()
        .find(|c| c.supports_vevent && !c.url.to_ascii_lowercase().contains("contact_birthdays"))
        .or_else(|| collections.iter().find(|c| c.supports_vevent))
        .or_else(|| collections.first())
}

impl HttpCalendarConnector {
    pub fn new() -> Self {
        Self::with_system(SystemCalendarConnector::new())
    }

    pub fn with_system(system: SystemCalendarConnector) -> Self {
        let client = Client::builder()
            .user_agent("Pomodorum/0.1")
            .build()
            .unwrap_or_else(|_| Client::new());
        let local_client = Client::builder()
            .user_agent("Pomodorum/0.1")
            .no_proxy()
            .build()
            .unwrap_or_else(|_| Client::new());
        let caldav_client = Client::builder()
            .user_agent("Pomodorum/0.1")
            .redirect(Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());
        let caldav_local_client = Client::builder()
            .user_agent("Pomodorum/0.1")
            .no_proxy()
            .redirect(Policy::none())
            .build()
            .unwrap_or_else(|_| Client::new());
        Self {
            client,
            local_client,
            caldav_client,
            caldav_local_client,
            system,
        }
    }

    fn client_for(&self, url: &str) -> &Client {
        if is_local_url(url) {
            &self.local_client
        } else {
            &self.client
        }
    }

    fn caldav_client_for(&self, url: &str) -> &Client {
        if is_local_url(url) {
            &self.caldav_local_client
        } else {
            &self.caldav_client
        }
    }

    async fn send_caldav_request(
        &self,
        method: Method,
        url: &str,
        account: &CalendarAccount,
        secret: Option<&str>,
        extra_headers: &[(&str, &str)],
        body: Option<&str>,
    ) -> Result<(reqwest::Response, String), DomainError> {
        let initial_url = url.to_string();
        let mut current_url = url.to_string();

        for _ in 0..=5 {
            let mut req = self
                .caldav_client_for(&current_url)
                .request(method.clone(), &current_url);
            if same_auth_scope(&initial_url, &current_url) {
                req = self.apply_auth(req, account, secret);
            }
            for (k, v) in extra_headers {
                req = req.header(*k, *v);
            }
            if let Some(b) = body {
                req = req.body(b.to_string());
            }
            let resp = req
                .send()
                .await
                .map_err(|e| DomainError::Storage(format!("{method} CalDAV falló: {e}")))?;

            let status = resp.status();
            if matches!(
                status,
                StatusCode::MOVED_PERMANENTLY
                    | StatusCode::FOUND
                    | StatusCode::SEE_OTHER
                    | StatusCode::TEMPORARY_REDIRECT
                    | StatusCode::PERMANENT_REDIRECT
            ) {
                if let Some(loc) = resp.headers().get(LOCATION).and_then(|v| v.to_str().ok()) {
                    current_url = resolve_href(&current_url, loc.trim());
                    continue;
                }
            }

            return Ok((resp, current_url));
        }

        Err(DomainError::Storage(format!(
            "demasiadas redirecciones CalDAV desde {initial_url}"
        )))
    }

    fn apply_auth(
        &self,
        req: reqwest::RequestBuilder,
        account: &CalendarAccount,
        secret: Option<&str>,
    ) -> reqwest::RequestBuilder {
        if let (Some(user), Some(pass)) = (
            account.username.as_deref().filter(|u| !u.is_empty()),
            secret.filter(|s| !s.is_empty()),
        ) {
            req.basic_auth(user, Some(pass))
        } else {
            req
        }
    }

    async fn pull_ics_feed(
        &self,
        account: &CalendarAccount,
        secret: Option<&str>,
        window_start_ms: i64,
        window_end_ms: i64,
    ) -> Result<PullCalendarResult, DomainError> {
        let url = normalize_calendar_url(&account.endpoint_url)?;
        let mut req = self.client_for(&url).get(&url);
        req = self.apply_auth(req, account, secret);
        if let Some(etag) = account.sync_cursor.as_deref().filter(|s| !s.is_empty()) {
            req = req.header(IF_NONE_MATCH, etag);
        }

        let resp = req
            .send()
            .await
            .map_err(|e| DomainError::Storage(format!("error HTTP leyendo ICS: {e}")))?;

        if resp.status() == StatusCode::NOT_MODIFIED {
            return Ok(PullCalendarResult {
                not_modified: true,
                ..Default::default()
            });
        }
        if !resp.status().is_success() {
            return Err(DomainError::Storage(format!(
                "ICS respondió HTTP {}",
                resp.status()
            )));
        }

        let next_etag = resp
            .headers()
            .get(ETAG)
            .and_then(|v| v.to_str().ok())
            .map(ToString::to_string);
        let body = resp
            .text()
            .await
            .map_err(|e| DomainError::Storage(format!("error leyendo cuerpo ICS: {e}")))?;

        let now_ms = Timestamp::now().as_millisecond();
        let events = parse_ics_events(
            &body,
            account.id,
            &account.display_name,
            &account.color_hex,
            window_start_ms,
            window_end_ms,
            now_ms,
        );

        Ok(PullCalendarResult {
            not_modified: false,
            events,
            next_cursor: next_etag,
            discovered_calendar_href: None,
            discovered_subcalendars: Vec::new(),
        })
    }

    async fn discover_caldav_collections(
        &self,
        account: &CalendarAccount,
        secret: Option<&str>,
        base_url: &str,
    ) -> Result<Vec<DiscoveredCalDavCollection>, DomainError> {
        if is_ics_feed_url(base_url) {
            return Err(DomainError::Storage(
                "Esta URL parece un feed .ics de solo lectura. Cámbiala al tipo 'Feed ICS / Webcal' en lugar de CalDAV."
                    .to_string(),
            ));
        }

        let propfind =
            Method::from_bytes(b"PROPFIND").map_err(|e| DomainError::Storage(e.to_string()))?;

        let principal_body = r#"<?xml version="1.0" encoding="utf-8" ?>
<D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:prop>
    <D:displayname/>
    <D:resourcetype/>
    <D:current-user-principal/>
    <C:calendar-home-set/>
  </D:prop>
</D:propfind>"#;

        let headers_depth0 = [
            ("Depth", "0"),
            (CONTENT_TYPE.as_str(), "application/xml; charset=utf-8"),
        ];
        let (mut resp, mut final_url) = self
            .send_caldav_request(
                propfind.clone(),
                base_url,
                account,
                secret,
                &headers_depth0,
                Some(principal_body),
            )
            .await?;

        if resp.status() == StatusCode::UNAUTHORIZED {
            return Err(DomainError::Storage(
                "CalDAV rechazó las credenciales (HTTP 401 Unauthorized). Revisa usuario y contraseña de aplicación."
                    .to_string(),
            ));
        }

        if matches!(
            resp.status(),
            StatusCode::FORBIDDEN | StatusCode::NOT_FOUND | StatusCode::METHOD_NOT_ALLOWED
        ) && !base_url.contains("/.well-known/caldav")
        {
            let well_known = format!("{}/.well-known/caldav", origin_of(base_url));
            if let Ok((wk_resp, wk_url)) = self
                .send_caldav_request(
                    propfind.clone(),
                    &well_known,
                    account,
                    secret,
                    &headers_depth0,
                    Some(principal_body),
                )
                .await
            {
                if wk_resp.status() == StatusCode::UNAUTHORIZED {
                    return Err(DomainError::Storage(
                        "CalDAV rechazó las credenciales (HTTP 401 Unauthorized). Revisa usuario y contraseña de aplicación."
                            .to_string(),
                    ));
                }
                if wk_resp.status().is_success() {
                    resp = wk_resp;
                    final_url = wk_url;
                }
            }
        }

        if !resp.status().is_success() {
            return Ok(Vec::new());
        }
        let xml = resp.text().await.unwrap_or_default();

        if is_calendar_resourcetype(&xml) {
            let display_name = extract_xml_tag_values(&xml, "displayname")
                .into_iter()
                .find(|s| !s.trim().is_empty());
            return Ok(vec![DiscoveredCalDavCollection {
                url: final_url,
                display_name,
                color_hex: None,
                supports_vevent: supports_vevent(&xml),
            }]);
        }

        let mut home_url = extract_href_inside(&xml, "calendar-home-set")
            .map(|href| resolve_href(&final_url, &href));

        if home_url.is_none() {
            if let Some(principal_href) = extract_href_inside(&xml, "current-user-principal") {
                let principal_url = resolve_href(&final_url, &principal_href);
                let home_query = r#"<?xml version="1.0" encoding="utf-8" ?>
<D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:prop>
    <C:calendar-home-set/>
  </D:prop>
</D:propfind>"#;
                let (p_resp, p_final_url) = self
                    .send_caldav_request(
                        propfind.clone(),
                        &principal_url,
                        account,
                        secret,
                        &headers_depth0,
                        Some(home_query),
                    )
                    .await?;
                if p_resp.status() == StatusCode::UNAUTHORIZED {
                    return Err(DomainError::Storage(
                        "CalDAV rechazó las credenciales (HTTP 401 Unauthorized). Revisa usuario y contraseña de aplicación."
                            .to_string(),
                    ));
                }
                if p_resp.status().is_success() {
                    let p_xml = p_resp.text().await.unwrap_or_default();
                    home_url = extract_href_inside(&p_xml, "calendar-home-set")
                        .map(|href| resolve_href(&p_final_url, &href));
                }
            }
        }

        if let Some(home) = home_url {
            let list_body = r#"<?xml version="1.0" encoding="utf-8" ?>
<D:propfind xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav" xmlns:A="http://apple.com/ns/ical/">
  <D:prop>
    <D:displayname/>
    <D:resourcetype/>
    <A:calendar-color/>
    <C:supported-calendar-component-set/>
  </D:prop>
</D:propfind>"#;
            let headers_depth1 = [
                ("Depth", "1"),
                (CONTENT_TYPE.as_str(), "application/xml; charset=utf-8"),
            ];
            if let Ok((list_resp, home_final_url)) = self
                .send_caldav_request(
                    propfind,
                    &home,
                    account,
                    secret,
                    &headers_depth1,
                    Some(list_body),
                )
                .await
            {
                if list_resp.status().is_success() {
                    let list_xml = list_resp.text().await.unwrap_or_default();
                    let home_trimmed = home_final_url.trim_end_matches('/');
                    let mut all_cals = Vec::new();

                    for block in extract_xml_tag_values(&list_xml, "response") {
                        if !is_calendar_resourcetype(&block) {
                            continue;
                        }
                        let Some(cal_href) = extract_xml_tag_values(&block, "href")
                            .into_iter()
                            .find(|h| !h.trim().is_empty())
                        else {
                            continue;
                        };
                        let resolved = resolve_href(&home_final_url, cal_href.trim());
                        if resolved.trim_end_matches('/') == home_trimmed {
                            continue;
                        }
                        let display_name = extract_xml_tag_values(&block, "displayname")
                            .into_iter()
                            .find(|s| !s.trim().is_empty());
                        let color_hex = extract_xml_tag_values(&block, "calendar-color")
                            .into_iter()
                            .find_map(|c| normalize_caldav_color(&c));
                        all_cals.push(DiscoveredCalDavCollection {
                            url: resolved,
                            display_name,
                            color_hex,
                            supports_vevent: supports_vevent(&block),
                        });
                    }

                    let vevent_cals: Vec<_> = all_cals
                        .iter()
                        .filter(|c| c.supports_vevent)
                        .cloned()
                        .collect();
                    if !vevent_cals.is_empty() {
                        return Ok(vevent_cals);
                    }
                    if !all_cals.is_empty() {
                        return Ok(all_cals);
                    }
                }
            }
        }

        Ok(Vec::new())
    }

    async fn resolve_write_collection_url(
        &self,
        account: &CalendarAccount,
        secret: Option<&str>,
    ) -> Result<String, DomainError> {
        if let Some(href) = account
            .calendar_href
            .as_deref()
            .filter(|s| !s.trim().is_empty())
        {
            let base = normalize_calendar_url(&account.endpoint_url)?;
            return Ok(resolve_href(&base, href.trim()));
        }
        let base = normalize_calendar_url(&account.endpoint_url)?;
        let collections = self
            .discover_caldav_collections(account, secret, &base)
            .await?;
        if let Some(primary) = pick_primary_write_collection(&collections) {
            return Ok(primary.url.clone());
        }
        Ok(base)
    }

    async fn pull_caldav(
        &self,
        account: &CalendarAccount,
        secret: Option<&str>,
        window_start_ms: i64,
        window_end_ms: i64,
    ) -> Result<PullCalendarResult, DomainError> {
        let root_url = normalize_calendar_url(&account.endpoint_url)?;
        if is_ics_feed_url(&root_url) {
            return Err(DomainError::Storage(
                "Esta URL parece un feed .ics de solo lectura. Cámbiala al tipo 'Feed ICS / Webcal' en lugar de CalDAV."
                    .to_string(),
            ));
        }

        let collections = self
            .discover_caldav_collections(account, secret, &root_url)
            .await?;

        let primary_href = if account.calendar_href.is_none() {
            pick_primary_write_collection(&collections)
                .map(|c| c.url.clone())
                .filter(|u| u != &root_url)
        } else {
            None
        };

        let discovered_subcalendars: Vec<CalendarSubcalendar> = collections
            .iter()
            .map(|c| {
                let enabled = account
                    .subcalendars
                    .iter()
                    .find(|s| s.href == c.url)
                    .map(|s| s.enabled)
                    .unwrap_or(true);
                CalendarSubcalendar {
                    href: c.url.clone(),
                    display_name: c
                        .display_name
                        .clone()
                        .unwrap_or_else(|| account.display_name.clone()),
                    color_hex: c
                        .color_hex
                        .clone()
                        .unwrap_or_else(|| account.color_hex.clone()),
                    enabled,
                }
            })
            .collect();

        let targets: Vec<DiscoveredCalDavCollection> = if collections.is_empty() {
            vec![DiscoveredCalDavCollection {
                url: caldav_collection_url(account)?,
                display_name: None,
                color_hex: None,
                supports_vevent: true,
            }]
        } else {
            collections
                .into_iter()
                .filter(|c| {
                    account
                        .subcalendars
                        .iter()
                        .find(|s| s.href == c.url)
                        .map(|s| s.enabled)
                        .unwrap_or(true)
                })
                .collect()
        };

        if targets.is_empty() {
            return Ok(PullCalendarResult {
                not_modified: false,
                events: Vec::new(),
                next_cursor: None,
                discovered_calendar_href: primary_href,
                discovered_subcalendars,
            });
        }

        let report =
            Method::from_bytes(b"REPORT").map_err(|e| DomainError::Storage(e.to_string()))?;
        let report_body = format!(
            r#"<?xml version="1.0" encoding="utf-8" ?>
<C:calendar-query xmlns:D="DAV:" xmlns:C="urn:ietf:params:xml:ns:caldav">
  <D:prop>
    <D:getetag/>
    <C:calendar-data/>
  </D:prop>
  <C:filter>
    <C:comp-filter name="VCALENDAR">
      <C:comp-filter name="VEVENT">
        <C:time-range start="{}" end="{}"/>
      </C:comp-filter>
    </C:comp-filter>
  </C:filter>
</C:calendar-query>"#,
            format_caldav_utc(window_start_ms),
            format_caldav_utc(window_end_ms),
        );

        let headers = [
            ("Depth", "1"),
            (CONTENT_TYPE.as_str(), "application/xml; charset=utf-8"),
        ];
        let now_ms = Timestamp::now().as_millisecond();
        let mut events = Vec::new();
        let mut succeeded_any = false;
        let mut first_err: Option<DomainError> = None;

        for target in &targets {
            let (resp, final_target_url) = match self
                .send_caldav_request(
                    report.clone(),
                    &target.url,
                    account,
                    secret,
                    &headers,
                    Some(&report_body),
                )
                .await
            {
                Ok(r) => r,
                Err(err) => {
                    if first_err.is_none() {
                        first_err = Some(err);
                    }
                    continue;
                }
            };

            if !resp.status().is_success() {
                let status = resp.status();
                let err = if status == StatusCode::UNAUTHORIZED {
                    DomainError::Storage(
                        "CalDAV rechazó las credenciales (HTTP 401 Unauthorized). Revisa usuario y contraseña de aplicación."
                            .to_string(),
                    )
                } else if status == StatusCode::FORBIDDEN {
                    if is_google_host(&final_target_url) {
                        DomainError::Storage(
                            "Google Calendar CalDAV requiere OAuth2 (HTTP 403). Mientras llega el Nivel 3, usa el tipo 'Feed ICS / Webcal' con la dirección secreta en formato iCal de Google."
                                .to_string(),
                        )
                    } else {
                        DomainError::Storage(format!(
                            "CalDAV REPORT en {final_target_url} respondió HTTP 403 Forbidden (verifica permisos, contraseña de aplicación o si la URL es un feed .ics de solo lectura)"
                        ))
                    }
                } else {
                    DomainError::Storage(format!(
                        "CalDAV REPORT en {final_target_url} respondió HTTP {status}"
                    ))
                };
                if first_err.is_none() {
                    first_err = Some(err);
                }
                continue;
            }

            let xml = match resp.text().await {
                Ok(t) => t,
                Err(e) => {
                    if first_err.is_none() {
                        first_err = Some(DomainError::Storage(format!(
                            "error leyendo XML CalDAV: {e}"
                        )));
                    }
                    continue;
                }
            };

            succeeded_any = true;
            let cal_name = target
                .display_name
                .as_deref()
                .unwrap_or(&account.display_name);
            let cal_color = target.color_hex.as_deref().unwrap_or(&account.color_hex);

            for ics_chunk in extract_xml_tag_values(&xml, "calendar-data") {
                let mut parsed = parse_ics_events(
                    &ics_chunk,
                    account.id,
                    cal_name,
                    cal_color,
                    window_start_ms,
                    window_end_ms,
                    now_ms,
                );
                events.append(&mut parsed);
            }
        }

        if !succeeded_any {
            if let Some(err) = first_err {
                return Err(err);
            }
        }

        Ok(PullCalendarResult {
            not_modified: false,
            events,
            next_cursor: None,
            discovered_calendar_href: primary_href,
            discovered_subcalendars,
        })
    }
}

impl CalendarConnector for HttpCalendarConnector {
    fn discover_system_calendars(
        &self,
    ) -> BoxFuture<'_, Result<Vec<SystemCalendarInfo>, DomainError>> {
        Box::pin(async move { self.system.discover_system_calendars().await })
    }

    fn pull_events<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        window_start_ms: i64,
        window_end_ms: i64,
    ) -> BoxFuture<'a, Result<PullCalendarResult, DomainError>> {
        Box::pin(async move {
            match account.provider {
                CalendarProviderKind::IcsFeed => {
                    self.pull_ics_feed(account, secret, window_start_ms, window_end_ms)
                        .await
                }
                CalendarProviderKind::CalDav => {
                    self.pull_caldav(account, secret, window_start_ms, window_end_ms)
                        .await
                }
                CalendarProviderKind::SystemNative => {
                    self.system
                        .pull_events(account, window_start_ms, window_end_ms)
                        .await
                }
                other => Err(DomainError::Storage(format!(
                    "proveedor {other:?} pendiente de Nivel 3 (OAuth2)"
                ))),
            }
        })
    }

    fn upsert_session_event<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        session: &'a Session,
        category_name: Option<&'a str>,
        task_title: Option<&'a str>,
        include_notes: bool,
        existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, DomainError>> {
        Box::pin(async move {
            if account.provider == CalendarProviderKind::SystemNative {
                return self
                    .system
                    .upsert_session_event(
                        account,
                        session,
                        category_name,
                        task_title,
                        include_notes,
                    )
                    .await;
            }
            if account.provider != CalendarProviderKind::CalDav {
                return Err(DomainError::Storage(
                    "la escritura de sesiones requiere CalDAV o calendario del sistema".to_string(),
                ));
            }
            let collection = self.resolve_write_collection_url(account, secret).await?;
            let resource_url = format!(
                "{}/pomodorum-{}.ics",
                collection.trim_end_matches('/'),
                session.id.0
            );
            let ics_body = build_session_vevent(session, category_name, task_title, include_notes);

            let mut headers = vec![(CONTENT_TYPE.as_str(), "text/calendar; charset=utf-8")];
            if let Some(etag) = existing_etag.filter(|e| !e.is_empty()) {
                headers.push((IF_MATCH.as_str(), etag));
            }
            let (resp, _) = self
                .send_caldav_request(
                    Method::PUT,
                    &resource_url,
                    account,
                    secret,
                    &headers,
                    Some(&ics_body),
                )
                .await?;

            if !resp.status().is_success() {
                return Err(DomainError::Storage(format!(
                    "CalDAV PUT respondió HTTP {}",
                    resp.status()
                )));
            }

            let next_etag = resp
                .headers()
                .get(ETAG)
                .and_then(|v| v.to_str().ok())
                .map(ToString::to_string);
            Ok(next_etag)
        })
    }

    fn delete_session_event<'a>(
        &'a self,
        account: &'a CalendarAccount,
        secret: Option<&'a str>,
        external_uid: &'a str,
        existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), DomainError>> {
        Box::pin(async move {
            if account.provider == CalendarProviderKind::SystemNative {
                return self
                    .system
                    .delete_session_event(account, external_uid)
                    .await;
            }
            if account.provider != CalendarProviderKind::CalDav {
                return Ok(());
            }
            let collection = self.resolve_write_collection_url(account, secret).await?;
            let file_stem = external_uid
                .strip_suffix("@pomodorum.app")
                .unwrap_or(external_uid);
            let resource_url = format!("{}/{file_stem}.ics", collection.trim_end_matches('/'),);

            let mut headers = Vec::new();
            if let Some(etag) = existing_etag.filter(|e| !e.is_empty()) {
                headers.push((IF_MATCH.as_str(), etag));
            }
            let (resp, _) = self
                .send_caldav_request(
                    Method::DELETE,
                    &resource_url,
                    account,
                    secret,
                    &headers,
                    None,
                )
                .await?;

            if resp.status().is_success() || resp.status() == StatusCode::NOT_FOUND {
                Ok(())
            } else {
                Err(DomainError::Storage(format!(
                    "CalDAV DELETE respondió HTTP {}",
                    resp.status()
                )))
            }
        })
    }
}

/// Conector vacío para pruebas o entornos sin red.
#[derive(Debug, Default)]
pub struct NoopCalendarConnector;

impl CalendarConnector for NoopCalendarConnector {
    fn pull_events<'a>(
        &'a self,
        _account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        _window_start_ms: i64,
        _window_end_ms: i64,
    ) -> BoxFuture<'a, Result<PullCalendarResult, DomainError>> {
        Box::pin(async { Ok(PullCalendarResult::default()) })
    }

    fn upsert_session_event<'a>(
        &'a self,
        _account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        _session: &'a Session,
        _category_name: Option<&'a str>,
        _task_title: Option<&'a str>,
        _include_notes: bool,
        _existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<Option<String>, DomainError>> {
        Box::pin(async { Ok(None) })
    }

    fn delete_session_event<'a>(
        &'a self,
        _account: &'a CalendarAccount,
        _secret: Option<&'a str>,
        _external_uid: &'a str,
        _existing_etag: Option<&'a str>,
    ) -> BoxFuture<'a, Result<(), DomainError>> {
        Box::pin(async { Ok(()) })
    }
}
