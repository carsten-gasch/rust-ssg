use serde::Deserialize;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize)]
pub struct SiteConfig {
    #[serde(default = "default_site_title")]
    pub title: String,
    #[serde(default)]
    pub base_url: String,
    #[serde(default = "default_nav")]
    pub nav: Vec<NavItem>,
}

#[derive(Debug, Deserialize)]
pub struct NavItem {
    pub label: String,
    pub url: String,
}

fn default_site_title() -> String {
    "Meine Seite".to_string()
}

fn default_nav() -> Vec<NavItem> {
    vec![
        NavItem {
            label: "Start".to_string(),
            url: "/".to_string(),
        },
        NavItem {
            label: "Tools".to_string(),
            url: "/tools/".to_string(),
        },
    ]
}

impl Default for SiteConfig {
    fn default() -> Self {
        Self {
            title: default_site_title(),
            base_url: String::new(),
            nav: default_nav(),
        }
    }
}

#[derive(Debug, Deserialize, Default)]
pub struct ToolMeta {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub category: String,
    #[serde(default = "default_tool_order")]
    pub order: i32,
    #[serde(default)]
    pub hidden: bool,
}

fn default_tool_order() -> i32 {
    100
}

pub fn load_site_config(site_dir: &Path) -> SiteConfig {
    let config_path = site_dir.join("site.toml");
    if !config_path.exists() {
        eprintln!(
            "Hinweis: Keine site.toml in '{}' gefunden, nutze Standardwerte.",
            site_dir.display()
        );
        return SiteConfig::default();
    }

    let raw = fs::read_to_string(&config_path).expect("Konnte site.toml nicht lesen");
    toml::from_str(&raw).unwrap_or_else(|e| {
        eprintln!("WARNUNG: Fehler in site.toml ({}), nutze Standardwerte.", e);
        SiteConfig::default()
    })
}
