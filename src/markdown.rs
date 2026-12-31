use pulldown_cmark::{Options, Parser, html};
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
    pub toc: Vec<TocEntry>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct TocEntry {
    pub level: u8,
    pub text: String,
    pub id: String,
}

pub fn parse_markdown_file(path: &Path, section: &str) -> Option<Page> {
    let raw = fs::read_to_string(path).ok()?;
    let (meta, md_body) = split_frontmatter(&raw);

    let slug = slugify(path.file_stem()?.to_str()?);
    let url = format!("/{}/{}/", section, slug);

    Some(Page {
        slug,
        section: section.to_string(),
        meta,
        raw_md: md_body.to_string(),
        html_content: String::new(),
        toc: Vec::new(),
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

pub fn render_markdown_with_toc(md: &str) -> (String, Vec<TocEntry>) {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_HEADING_ATTRIBUTES);
    options.insert(Options::ENABLE_GFM);
    options.insert(Options::ENABLE_SMART_PUNCTUATION);

    let parser = Parser::new_ext(md, options);
    let mut raw_html = String::new();
    html::push_html(&mut raw_html, parser);

    // Überschriften (h2-h6) parsen, ggf. id="..." ergänzen und TOC sammeln
    let heading_re = Regex::new(r"(?s)<h([2-6])([^>]*)>(.*?)</h[2-6]>").unwrap();
    let id_re = Regex::new(r#"id="([^"]+)""#).unwrap();
    let tag_strip_re = Regex::new(r"<[^>]+>").unwrap();

    let mut toc = Vec::new();
    let mut used_ids: HashSet<String> = HashSet::new();

    let html_with_ids = heading_re
        .replace_all(&raw_html, |caps: &regex::Captures| {
            let level: u8 = caps[1].parse().unwrap_or(2);
            let attrs = &caps[2];
            let inner_html = &caps[3];

            let plain_text = tag_strip_re.replace_all(inner_html, "").trim().to_string();

            let (final_id, final_attrs) = if let Some(id_cap) = id_re.captures(attrs) {
                let existing = id_cap[1].to_string();
                used_ids.insert(existing.clone());
                (existing, attrs.to_string())
            } else {
                let base_id = slugify(&plain_text);
                let mut candidate = base_id.clone();
                let mut counter = 2;
                while used_ids.contains(&candidate) {
                    candidate = format!("{}-{}", base_id, counter);
                    counter += 1;
                }
                used_ids.insert(candidate.clone());
                (
                    candidate.clone(),
                    format!(r#"{} id="{}""#, attrs, candidate),
                )
            };

            toc.push(TocEntry {
                level,
                text: plain_text,
                id: final_id,
            });

            format!("<h{}{}>{}</h{}>", level, final_attrs, inner_html, level)
        })
        .to_string();

    (html_with_ids, toc)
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
        .replace([' ', '_'], "-")
}
