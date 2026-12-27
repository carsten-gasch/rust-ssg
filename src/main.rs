mod config;
mod fs_utils;
mod markdown;
mod render;
mod server;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::Path;
use walkdir::WalkDir;

use crate::config::load_site_config;
use crate::fs_utils::copy_dir_all;
use crate::markdown::{parse_markdown_file, render_markdown_with_toc, resolve_wikilinks, slugify, Page};
use crate::render::{
    build_blog_index_page, build_index_page, build_static_pages, build_taxonomy_pages,
    build_tools_index_page, build_wiki_index_page, render_sidebar_html, sync_tools_layout,
    wrap_layout,prepend_toc_to_sidebar
};
use crate::server::start_server;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 3 {
        eprintln!("Nutzung: {} <site-ordner> <output-ordner> [--serve]", args[0]);
        eprintln!("Beispiel: {} sites/demo public/demo --serve", args[0]);
        std::process::exit(1);
    }

    let site_dir = Path::new(&args[1]);
    let out_dir = Path::new(&args[2]);
    let serve = args.iter().any(|a| a == "--serve" || a == "-s");

    // 0. site.toml laden
    let config = load_site_config(site_dir);
    println!("Baue '{}' ({}) ...", config.title, site_dir.display());
    if !config.base_url.is_empty() {
        println!("Base-URL: {}", config.base_url);
    }

    // Output-Ordner leeren / neu anlegen
    if out_dir.exists() {
        fs::remove_dir_all(out_dir).expect("Konnte Output-Ordner nicht löschen");
    }
    fs::create_dir_all(out_dir).expect("Konnte Output-Ordner nicht erstellen");

    // 1. Statische Dateien & eigene Tools 1:1 kopieren
    copy_dir_all(&site_dir.join("static"), &out_dir.join("static"));
    copy_dir_all(&site_dir.join("tools"), &out_dir.join("tools"));

    // 2a. Pass 1: Alle Markdown-Seiten einlesen
    let mut pages = Vec::new();
    let content_dir = site_dir.join("content");

    for section in ["blog", "wiki"] {
        let section_dir = content_dir.join(section);
        if !section_dir.exists() {
            continue;
        }
        for entry in WalkDir::new(&section_dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.extension().and_then(|s| s.to_str()) == Some("md") {
                if let Some(page) = parse_markdown_file(path, section) {
                    pages.push(page);
                }
            }
        }
    }

    // Nach Datum absteigend sortieren (hilfreich für den Blog)
    pages.sort_by(|a, b| b.meta.date.cmp(&a.meta.date));

    // Alle gültigen Wiki-Slugs sammeln
    let valid_wiki_slugs: HashSet<String> = pages
        .iter()
        .filter(|p| p.section == "wiki")
        .map(|p| slugify(&p.slug))
        .collect();

    // 2b. Pass 2: Wikilinks auflösen, tote Links prüfen, Backlinks sammeln & HTML bauen
    let mut backlinks: HashMap<String, Vec<(String, String, String)>> = HashMap::new();

    for page in &mut pages {
        let source_label = format!("{}/{}.md", page.section, page.slug);
        let (processed_md, targets) =
            resolve_wikilinks(&page.raw_md, &source_label, &valid_wiki_slugs);

        let mut seen_targets = HashSet::new();
        for target_slug in targets {
            if seen_targets.insert(target_slug.clone()) && target_slug != slugify(&page.slug) {
                backlinks.entry(target_slug).or_default().push((
                    page.meta.title.clone(),
                    page.url.clone(),
                    page.section.clone(),
                ));
            }
        }

        let (html, toc) = render_markdown_with_toc(&processed_md);
        page.html_content = html;
        page.toc = toc;
    }

    // 3. Taxonomien sammeln
    let mut tags_map: BTreeMap<String, Vec<&Page>> = BTreeMap::new();
    let mut cats_map: BTreeMap<String, Vec<&Page>> = BTreeMap::new();

    for page in &pages {
        for tag in &page.meta.tags {
            tags_map.entry(tag.clone()).or_default().push(page);
        }
        for cat in &page.meta.categories {
            cats_map.entry(cat.clone()).or_default().push(page);
        }
    }

    // 3b. Sidebar (Tag-Cloud & Kategorien) einmalig für alle Seiten generieren
    let sidebar_html = render_sidebar_html(&tags_map, &cats_map);

    // 4. Einzelseiten generieren (inkl. Backlinks für Wiki-Seiten)
    for page in &pages {
        let page_dir = out_dir.join(&page.section).join(&page.slug);
        fs::create_dir_all(&page_dir).unwrap();

        let tags_html: Vec<String> = page
            .meta
            .tags
            .iter()
            .map(|t| format!(r#"<a class="tag" href="/tags/{}/">#{}</a>"#, slugify(t), t))
            .collect();

        let cats_html: Vec<String> = page
            .meta
            .categories
            .iter()
            .map(|c| format!(r#"<a class="cat" href="/categories/{}/">{}</a>"#, slugify(c), c))
            .collect();

        let backlinks_html = if page.section == "wiki" {
            if let Some(refs) = backlinks.get(&slugify(&page.slug)) {
                let items: Vec<String> = refs
                    .iter()
                    .map(|(title, url, sec)| {
                        format!(
                            r#"<li><span class="badge">{}</span> <a href="{}">{}</a></li>"#,
                            sec, url, title
                        )
                    })
                    .collect();
                format!(
                    r#"<section class="backlinks">
                        <hr>
                        <h2>Erwähnt in</h2>
                        <ul>{}</ul>
                    </section>"#,
                    items.join("\n")
                )
            } else {
                String::new()
            }
        } else {
            String::new()
        };

        let body = format!(
            r#"<article>
                <h1>{}</h1>
                <div class="meta">{} {} {}</div>
                <hr>
                {}
                {}
            </article>"#,
            page.meta.title,
            if !page.meta.date.is_empty() {
                format!("<span>{}</span>", page.meta.date)
            } else {
                String::new()
            },
            cats_html.join(" "),
            tags_html.join(" "),
            page.html_content,
            backlinks_html
        );

        let page_sidebar = prepend_toc_to_sidebar(&sidebar_html, &page.toc);
        let full_html = wrap_layout(&page.meta.title, &body, &page_sidebar, &config);
        fs::write(page_dir.join("index.html"), full_html).unwrap();
    }

    // 5. Tag- & Kategorie-Übersichtsseiten generieren
    build_taxonomy_pages(out_dir, "tags", "Tag", &tags_map, &sidebar_html, &config);
    build_taxonomy_pages(
        out_dir,
        "categories",
        "Kategorie",
        &cats_map,
        &sidebar_html,
        &config,
    );

    // 6. Automatische /tools/index.html generieren & Nav/Footer in Tools injizieren
    build_tools_index_page(site_dir, out_dir, &sidebar_html, &config);
    sync_tools_layout(out_dir, &config);

    // 6b. Statische Seiten (/impressum/, /datenschutz/, ...) generieren
    build_static_pages(site_dir, out_dir, &sidebar_html, &config, &valid_wiki_slugs);

    // 6c. Übersichtsseiten für /blog/ und /wiki/ generieren
    build_blog_index_page(out_dir, &pages, &sidebar_html, &config);
    build_wiki_index_page(out_dir, &pages, &sidebar_html, &config);

    // 7. Aufgeräumte Startseite (Index) generieren
    build_index_page(out_dir, &pages, &sidebar_html, &config);

    println!(
        "Fertig! {} Seiten generiert in {}",
        pages.len(),
        out_dir.display()
    );

    // 8. Optionalen Dev-Server starten
    if serve {
        start_server(out_dir, "127.0.0.1:8080");
    }
}
