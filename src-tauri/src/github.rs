//! Releases publicadas no GitHub (só leitura, sem login). A única rede que o Flamingo usa.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Asset {
    pub name: String,
    pub size: u64,
    /// Hex do sha256 publicado pelo GitHub (`digest: "sha256:<hex>"`). Sem ele não instalamos.
    pub sha256: Option<String>,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Release {
    pub tag: String,
    pub titulo: String,
    /// O texto da release sem títulos de markdown, até 280 caracteres.
    pub resumo: String,
    /// A release pede para compilar shaders e pipelines do zero ("Shader recompile: yes").
    pub recompila: bool,
    pub publicada: String,
    pub prerelease: bool,
    pub assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct RawAsset {
    name: String,
    size: u64,
    #[serde(default)]
    digest: Option<String>,
    browser_download_url: String,
}

#[derive(Deserialize)]
struct RawRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<RawAsset>,
}

pub fn parse_releases(json: &str) -> Result<Vec<Release>, String> {
    let raw: Vec<RawRelease> =
        serde_json::from_str(json).map_err(|_| "Resposta inesperada do GitHub".to_string())?;
    Ok(raw
        .into_iter()
        .map(|r| Release {
            titulo: r.name.filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone()),
            resumo: summary(r.body.as_deref().unwrap_or("")),
            recompila: pede_recompilar(r.body.as_deref().unwrap_or("")),
            publicada: r.published_at.unwrap_or_default(),
            prerelease: r.prerelease,
            tag: r.tag_name,
            assets: r
                .assets
                .into_iter()
                .map(|a| Asset {
                    sha256: a.digest.and_then(|d| d.strip_prefix("sha256:").map(str::to_owned)),
                    name: a.name,
                    size: a.size,
                    url: a.browser_download_url,
                })
                .collect(),
        })
        .collect())
}

/// Texto corrido da release: sem linhas de título (`#`), marcadores no começo e espaços repetidos.
fn summary(body: &str) -> String {
    let text = body
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.trim_start_matches(['-', '*', '>', ' ']))
        .collect::<Vec<_>>()
        .join(" ")
        .replace(['#', '`', '*'], "");
    if text.chars().count() <= 280 {
        return text;
    }
    let cut: String = text.chars().take(279).collect();
    format!("{}…", cut.trim_end())
}

/// "**Shader recompile: yes**" no texto da release (o autor recomenda compilar do zero).
fn pede_recompilar(body: &str) -> bool {
    let t = body.replace('*', "").to_lowercase();
    t.split("shader recompile:").skip(1).any(|resto| resto.trim_start().starts_with("yes"))
}

/// Cliente HTTPS com o TLS do próprio Windows (SChannel): nada de biblioteca de criptografia extra.
pub fn agent() -> ureq::Agent {
    use ureq::tls::{TlsConfig, TlsProvider};
    ureq::Agent::config_builder()
        .tls_config(TlsConfig::builder().provider(TlsProvider::NativeTls).build())
        // Internet que cai no meio não pode deixar a barra parada para sempre.
        .timeout_connect(Some(std::time::Duration::from_secs(20)))
        .timeout_recv_response(Some(std::time::Duration::from_secs(30)))
        .timeout_recv_body(Some(std::time::Duration::from_secs(30 * 60)))
        .build()
        .into()
}

/// `GET https://api.github.com/repos/<repo>/releases?per_page=30`.
pub fn fetch_releases(repo: &str) -> Result<Vec<Release>, String> {
    let url = format!("https://api.github.com/repos/{repo}/releases?per_page=30");
    let mut resp = agent()
        .get(&url)
        .header("User-Agent", "Flamingo")
        .header("Accept", "application/vnd.github+json")
        .call()
        .map_err(|e| e.to_string())?;
    let text = resp.body_mut().read_to_string().map_err(|e| e.to_string())?;
    parse_releases(&text)
}

/// `v2026.12.06-amd-4.5.1` -> `4.5.1`; tags sem `-amd-` ficam sem o `v`.
pub fn display_version(tag: &str) -> String {
    if let Some(v) = tag.strip_prefix("amd-") {
        return v.to_owned();
    }
    match tag.rfind("-amd-") {
        // "v1.3.1-amd-rc.3": o número vem antes ("1.3.1-rc.3").
        Some(i) if !tag[i + 5..].starts_with(|c: char| c.is_ascii_digit()) => {
            format!("{}-{}", tag[..i].trim_start_matches('v'), &tag[i + 5..])
        }
        Some(i) => tag[i + 5..].to_owned(),
        None => tag.trim_start_matches('v').to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARP: &str = include_str!("../tests/fixtures/releases-larp-amd.json");

    #[test]
    fn parses_real_api_output() {
        let r = parse_releases(LARP).unwrap();
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].tag, "v2026.12.06-amd-4.5.1");
        let zip = r[0].assets.iter().find(|a| a.name == "larp-amd-fix-4.5.1.zip").unwrap();
        assert_eq!(zip.size, 126979730);
        assert_eq!(zip.sha256.as_deref(), Some("4e53c149008976c042e50523ddd2226dab8c53d5c9bbee5860608b21efe314fe"));
        assert!(r[0].resumo.chars().count() <= 280);
        assert!(!r[0].resumo.contains('#'));
    }

    #[test]
    fn missing_digest_is_none() {
        let json = r#"[{"tag_name":"v1","assets":[{"name":"a.zip","size":1,"browser_download_url":"https://x/a.zip"}]}]"#;
        assert_eq!(parse_releases(json).unwrap()[0].assets[0].sha256, None);
    }

    #[test]
    fn garbage_is_error() {
        assert!(parse_releases("{\"message\":\"API rate limit exceeded\"}").is_err());
    }

    /// Consulta real (só leitura). Roda só com `-- --ignored`.
    #[test]
    #[ignore]
    fn live_fetch_larp_amd() {
        let r = fetch_releases("iceboerg00/larp-amd").unwrap();
        assert!(r.iter().any(|x| x.assets.iter().any(|a| a.sha256.is_some())));
        println!("mais nova: {}", r[0].tag);
    }

    #[test]
    fn summary_drops_bold_markers() {
        let json = r#"[{"tag_name":"v1","body":"**Crash fixed.** Please update.\n\n**Shader recompile: yes**, once."}]"#;
        let r = &parse_releases(json).unwrap()[0];
        assert_eq!(r.resumo, "Crash fixed. Please update. Shader recompile: yes, once.");
    }

    #[test]
    fn detects_full_shader_recompile() {
        let body = |b: &str| {
            let json = serde_json::json!([{ "tag_name": "v1", "body": b }]).to_string();
            parse_releases(&json).unwrap()[0].recompila
        };
        assert!(body("**Shader recompile: yes**, once (about 13 minutes)"));
        assert!(body("shader recompile: YES"));
        assert!(!body("**Shader recompile: no**"));
        assert!(!body("Crash fixed."));
        assert!(parse_releases(LARP).unwrap()[0].recompila);
    }

    #[test]
    fn display_versions() {
        assert_eq!(display_version("v2026.12.06-amd-4.5.1"), "4.5.1");
        // desde a 4.6 a tag é só "amd-4.6"
        assert_eq!(display_version("amd-4.6"), "4.6");
        assert_eq!(display_version("v3.6"), "3.6");
        assert_eq!(display_version("v1.3.1-amd-rc.3"), "1.3.1-rc.3");
        assert_eq!(display_version("v2026.12.04.01"), "2026.12.04.01");
    }
}
