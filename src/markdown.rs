use pulldown_cmark::{html, Options, Parser};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Deserialize, Default)]
pub struct Frontmatter {
    pub title: String,
    #[serde(default)]
    pub date: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub categories: Vec<String>,
}

#[derive(Debug)]
pub struct Page {
    pub slug: String,
    pub section: String, // "blog" oder "wiki"
    pub meta: Frontmatter,
    pub raw_md: String,
    pub html_content: String,
    pub url: String,
}

pub fn parse_markdown_file(path: &Path, section: &str) -> Option<Page> {
    let raw = fs::read_to_string(path).ok()?;
    let (meta, md_body) = split_frontmatter(&raw);

    let slug = path.file_stem()?.to_str()?.to_string();
    let url = format!("/{}/{}/", section, slug);

    Some(Page {
        slug,
        section: section.to_string(),
        meta,
        raw_md: md_body.to_string(),
        html_content: String::new(),
        url,
    })
}

pub fn split_frontmatter(raw: &str) -> (Frontmatter, &str) {
    if let Some(stripped) = raw.strip_prefix("---\n") {
        if let Some(end_idx) = stripped.find("\n---") {
            let yaml_str = &stripped[..end_idx];
            let body = stripped[end_idx + 4..].trim_start();
            let meta: Frontmatter = serde_yaml::from_str(yaml_str).unwrap_or_default();
            return (meta, body);
        }
    }
    (Frontmatter::default(), raw)
}

pub fn render_markdown(md: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);

    let parser = Parser::new_ext(md, options);
    let mut html_content = String::new();
    html::push_html(&mut html_content, parser);
    html_content
}

pub fn resolve_wikilinks(
    input: &str,
    source_label: &str,
    valid_wiki_slugs: &HashSet<String>,
) -> (String, Vec<String>) {
    let re = Regex::new(r"\[\[([^\]|]+)(?:\|([^\]]+))?\]\]").unwrap();
    let mut found_targets = Vec::new();

    let processed = re
        .replace_all(input, |caps: &regex::Captures| {
            let target = caps[1].trim();
            let label = caps.get(2).map_or(target, |m| m.as_str().trim());
            let target_slug = slugify(target);

            if valid_wiki_slugs.contains(&target_slug) {
                found_targets.push(target_slug.clone());
                format!("[{}](/wiki/{}/)", label, target_slug)
            } else {
                eprintln!(
                    "WARNUNG: Toter Wikilink [[{}]] in '{}'",
                    target, source_label
                );
                format!(
                    r#"<span class="broken-link" title="Ziel nicht gefunden">{}</span>"#,
                    label
                )
            }
        })
        .to_string();

    (processed, found_targets)
}

pub fn slugify(s: &str) -> String {
    s.to_lowercase()
        .replace('ä', "ae")
        .replace('ö', "oe")
        .replace('ü', "ue")
        .replace('ß', "ss")
        .replace(' ', "-")
}
