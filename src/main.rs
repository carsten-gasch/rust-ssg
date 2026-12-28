mod config;
mod fs_utils;
mod markdown;
mod render;
mod server;

use std::collections::HashSet;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::config::load_site_config;
use crate::fs_utils::copy_dir_all;
use crate::markdown::{parse_markdown_file, render_markdown_with_toc, resolve_wikilinks, Page};
use crate::render::{
    build_blog_index_page, build_home_page, build_static_pages, build_taxonomy_pages,
    build_tools_index_page, build_wiki_index_page, prepend_toc_to_sidebar, render_sidebar_html,
    sync_tools_layout, wrap_layout,
};
use crate::server::start_server;

fn main() {
    let args: Vec<String> = env::args().collect();

    let mut serve = false;
    let mut positional: Vec<String> = Vec::new();
    for arg in &args[1..] {
        if arg == "--serve" {
            serve = true;
        } else {
            positional.push(arg.clone());
        }
    }

    let site_dir = positional
        .first()
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let out_dir = positional
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("public"));

    build_site(&site_dir, &out_dir);

    if serve {
        start_server(&out_dir, "127.0.0.1:8080");
    }
}

fn build_site(site_dir: &Path, out_dir: &Path) {
    let config = load_site_config(site_dir);

    if out_dir.exists() {
        let _ = fs::remove_dir_all(out_dir);
    }
    fs::create_dir_all(out_dir).expect("Konnte Output-Verzeichnis nicht anlegen");

    // 1. Statische Dateien & Tools kopieren
    let static_src = site_dir.join("static");
    if static_src.exists() {
        copy_dir_all(&static_src, &out_dir.join("static"));
    }

    let tools_src = site_dir.join("tools");
    if tools_src.exists() {
        copy_dir_all(&tools_src, &out_dir.join("tools"));
    }

    // 2. Pass 1: Alle Blog- und Wiki-Markdown-Dateien einlesen & gültige Wiki-Slugs sammeln
    let mut pages: Vec<Page> = Vec::new();
    let mut valid_wiki_slugs: HashSet<String> = HashSet::new();

    for section in ["blog", "wiki"] {
        let section_dir = site_dir.join("content").join(section);
        if !section_dir.exists() {
            continue;
        }

        for entry in WalkDir::new(&section_dir)
            .into_iter()
            .filter_map(|e| e.ok())
        {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("md") {
                if let Some(page) = parse_markdown_file(path, section) {
                    if section == "wiki" {
                        valid_wiki_slugs.insert(page.slug.clone());
                    }
                    pages.push(page);
                }
            }
        }
    }

    // Neueste Blogposts zuerst (falls Datum vorhanden)
    pages.sort_by(|a, b| {
        b.meta
            .date
            .cmp(&a.meta.date)
            .then_with(|| a.meta.title.cmp(&b.meta.title))
    });

    // 3. Pass 2: Wikilinks auflösen, Markdown + TOC rendern
    for page in &mut pages {
        let (processed_md, _links) = resolve_wikilinks(&page.raw_md, &page.slug, &valid_wiki_slugs);
        let (html, toc) = render_markdown_with_toc(&processed_md);
        page.html_content = html;
        page.toc = toc;
    }

    // 4. Globale Sidebar (Kategorien & Tag-Cloud) aufbauen
    let sidebar_html = render_sidebar_html(&pages);

    // 5. Einzelne Blog- und Wiki-Seiten schreiben
    for page in &pages {
        let meta_line = if !page.meta.date.is_empty() {
            format!(r#"<p class="page-meta">{}</p>"#, page.meta.date)
        } else {
            String::new()
        };

        let body = format!(
            r#"<article class="content-page">
                <h1>{}</h1>
                {}
                {}
            </article>"#,
            page.meta.title, meta_line, page.html_content
        );

        let page_sidebar = prepend_toc_to_sidebar(&sidebar_html, &page.toc);
        let full_html = wrap_layout(&page.meta.title, &body, &page_sidebar, &config);

        let target_dir = out_dir.join(&page.section).join(&page.slug);
        fs::create_dir_all(&target_dir).expect("Konnte Seiten-Verzeichnis nicht anlegen");
        fs::write(target_dir.join("index.html"), full_html)
            .expect("Konnte index.html nicht schreiben");
    }

    // 6. Übersichts-, Taxonomie-, Tool- und statische Seiten bauen
    build_blog_index_page(out_dir, &pages, &sidebar_html, &config);
    build_wiki_index_page(out_dir, &pages, &sidebar_html, &config);
    build_taxonomy_pages(out_dir, &pages, &sidebar_html, &config);
    build_static_pages(site_dir, out_dir, &valid_wiki_slugs, &sidebar_html, &config);
    build_tools_index_page(site_dir, out_dir, &sidebar_html, &config);
    sync_tools_layout(out_dir, &config);
    build_home_page(
        site_dir,
        out_dir,
        &pages,
        &valid_wiki_slugs,
        &sidebar_html,
        &config,
    );

    println!(
        "Build fertig: {} Seiten nach {} generiert.",
        pages.len(),
        out_dir.display()
    );
}
