use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::Path;

use walkdir::WalkDir;

use crate::config::{SiteConfig, ToolMeta};
use crate::markdown::{
    Page, TocEntry, render_markdown_with_toc, resolve_wikilinks, slugify, split_frontmatter,
};
use regex::Regex;

pub fn render_sidebar_html(pages: &[Page]) -> String {
    let mut cats: BTreeMap<String, usize> = BTreeMap::new();
    let mut tags: BTreeMap<String, usize> = BTreeMap::new();

    for page in pages {
        for cat in &page.meta.categories {
            *cats.entry(cat.clone()).or_insert(0) += 1;
        }
        for tag in &page.meta.tags {
            *tags.entry(tag.clone()).or_insert(0) += 1;
        }
    }

    let min_count = tags.values().copied().min().unwrap_or(1);
    let max_count = tags.values().copied().max().unwrap_or(1);

    let tag_cloud_html: Vec<String> = tags
        .iter()
        .map(|(tag, &count)| {
            let size = if max_count == min_count {
                0.95
            } else {
                let ratio = (count - min_count) as f32 / (max_count - min_count) as f32;
                0.8 + ratio * 0.55 // Skaliert von 0.8rem bis 1.35rem
            };
            format!(
                r#"<a class="cloud-tag" href="/tags/{}/" style="font-size: {:.2}rem;" title="{} Beitrag/Beiträge">#{}</a>"#,
                slugify(tag),
                size,
                count,
                tag
            )
        })
        .collect();

    let cat_links: Vec<String> = cats
        .iter()
        .map(|(cat, &count)| {
            format!(
                r#"<li><a href="/categories/{}/">{}</a> <span class="count">({})</span></li>"#,
                slugify(cat),
                cat,
                count
            )
        })
        .collect();

    format!(
        r#"<aside class="sidebar">
            <section class="sidebar-box">
                <h3>Kategorien</h3>
                <ul class="sidebar-cats">{}</ul>
            </section>
            <section class="sidebar-box">
                <h3>Tags</h3>
                <div class="tag-cloud">{}</div>
            </section>
        </aside>"#,
        if cat_links.is_empty() {
            "<li>Noch keine Kategorien</li>".to_string()
        } else {
            cat_links.join("\n")
        },
        if tag_cloud_html.is_empty() {
            r#"<span class="hint">Noch keine Tags</span>"#.to_string()
        } else {
            tag_cloud_html.join("\n")
        }
    )
}

pub fn render_toc_box(toc: &[TocEntry]) -> String {
    if toc.is_empty() {
        return String::new();
    }

    let items: Vec<String> = toc
        .iter()
        .map(|entry| {
            let indent_class = format!("toc-l{}", entry.level);
            format!(
                r##"<li class="{}"><a href="#{}">{}</a></li>"##,
                indent_class, entry.id, entry.text
            )
        })
        .collect();

    format!(
        r#"<section class="sidebar-box toc-box">
            <h3>Inhalt</h3>
            <ul class="sidebar-toc">{}</ul>
        </section>"#,
        items.join("\n")
    )
}

pub fn prepend_toc_to_sidebar(sidebar_html: &str, toc: &[TocEntry]) -> String {
    let toc_html = render_toc_box(toc);
    if toc_html.is_empty() {
        return sidebar_html.to_string();
    }
    sidebar_html.replacen(
        r#"<aside class="sidebar">"#,
        &format!(r#"<aside class="sidebar">{}"#, toc_html),
        1,
    )
}

pub fn wrap_layout(
    page_title: &str,
    body: &str,
    sidebar_html: &str,
    config: &SiteConfig,
) -> String {
    let full_title = format!("{} | {}", page_title, config.title);
    let header_html = render_header_html(config);

    format!(
        r#"<!DOCTYPE html>
<html lang="de">
<head>
    <meta charset="UTF-8">
    <meta name="viewport" content="width=device-width, initial-scale=1.0">
    <title>{}</title>
    <link rel="stylesheet" href="/static/style.css">
</head>
<body>
        {}
    <div class="layout">
        <main>
            {}
        </main>
        {}
    </div>
    <footer>
        <hr>
        <p>
            <a href="/impressum/">Impressum</a> |
            <a href="/datenschutz/">Datenschutzerklärung</a>
        </p>
    </footer>
</body>
</html>"#,
        full_title, header_html, body, sidebar_html
    )
}

fn render_default_home_body(pages: &[Page], config: &SiteConfig) -> String {
    let mut blog_items = Vec::new();
    let mut wiki_items = Vec::new();

    for p in pages {
        if p.section == "blog" {
            let date_html = if !p.meta.date.is_empty() {
                format!(r#"<span class="post-date">{}</span>"#, p.meta.date)
            } else {
                String::new()
            };
            blog_items.push(format!(
                r#"<li>{} <a href="{}">{}</a></li>"#,
                date_html, p.url, p.meta.title
            ));
        } else {
            wiki_items.push(format!(
                r#"<li><a href="{}">{}</a></li>"#,
                p.url, p.meta.title
            ));
        }
    }

    format!(
        r#"
        <h1>{}</h1>
        <section class="home-section">
            <h2>Neueste Blogbeiträge</h2>
            <ul class="post-list">{}</ul>
        </section>
        <section class="home-section">
            <h2>Wiki</h2>
            <ul class="wiki-list">{}</ul>
        </section>
        "#,
        config.title,
        if blog_items.is_empty() {
            "<li>Noch keine Blogbeiträge vorhanden.</li>".to_string()
        } else {
            blog_items
                .into_iter()
                .take(5)
                .collect::<Vec<_>>()
                .join("\n")
        },
        if wiki_items.is_empty() {
            "<li>Noch keine Wiki-Seiten vorhanden.</li>".to_string()
        } else {
            wiki_items.join("\n")
        }
    )
}

pub fn build_home_page(
    site_dir: &Path,
    out_dir: &Path,
    pages: &[Page],
    valid_wiki_slugs: &HashSet<String>,
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let custom_home = site_dir.join("content").join("pages").join("home.md");

    let (title, body, page_sidebar) = if custom_home.exists() {
        let raw = fs::read_to_string(&custom_home).unwrap_or_default();
        let (meta, md_body) = split_frontmatter(&raw);
        let (processed_md, _) = resolve_wikilinks(md_body, "pages/home.md", valid_wiki_slugs);
        let (html_content, toc) = render_markdown_with_toc(&processed_md);

        let page_title = if meta.title.is_empty() {
            config.title.clone()
        } else {
            meta.title
        };

        let body_html = format!(
            "<article><h1>{}</h1><hr>{}</article>",
            page_title, html_content
        );
        let sb = prepend_toc_to_sidebar(sidebar_html, &toc);
        (page_title, body_html, sb)
    } else {
        let default_body = render_default_home_body(pages, config);
        ("Start".to_string(), default_body, sidebar_html.to_string())
    };

    fs::write(
        out_dir.join("index.html"),
        wrap_layout(&title, &body, &page_sidebar, config),
    )
    .unwrap();
}

pub fn build_blog_index_page(
    out_dir: &Path,
    pages: &[Page],
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let blog_dir = out_dir.join("blog");
    fs::create_dir_all(&blog_dir).unwrap();

    let items: Vec<String> = pages
        .iter()
        .filter(|p| p.section == "blog")
        .map(|p| {
            let date_html = if !p.meta.date.is_empty() {
                format!(r#"<span class="post-date">{}</span>"#, p.meta.date)
            } else {
                String::new()
            };
            let tags_html: Vec<String> = p
                .meta
                .tags
                .iter()
                .map(|t| format!(r#"<a class="tag" href="/tags/{}/">#{}</a>"#, slugify(t), t))
                .collect();
            format!(
                r#"<li>{} <a href="{}">{}</a> {}</li>"#,
                date_html,
                p.url,
                p.meta.title,
                tags_html.join(" ")
            )
        })
        .collect();

    let list_html = if items.is_empty() {
        "<p>Noch keine Blogbeiträge vorhanden.</p>".to_string()
    } else {
        format!(r#"<ul class="post-list">{}</ul>"#, items.join("\n"))
    };

    let body = format!("<h1>Blog</h1>{}", list_html);
    fs::write(
        blog_dir.join("index.html"),
        wrap_layout("Blog", &body, sidebar_html, config),
    )
    .unwrap();
}

pub fn build_wiki_index_page(
    out_dir: &Path,
    pages: &[Page],
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let wiki_dir = out_dir.join("wiki");
    fs::create_dir_all(&wiki_dir).unwrap();

    let mut grouped: BTreeMap<String, Vec<&Page>> = BTreeMap::new();

    for p in pages.iter().filter(|p| p.section == "wiki") {
        if p.meta.categories.is_empty() {
            grouped.entry("Allgemein".to_string()).or_default().push(p);
        } else {
            for cat in &p.meta.categories {
                grouped.entry(cat.clone()).or_default().push(p);
            }
        }
    }

    let body_content = if grouped.is_empty() {
        "<p>Noch keine Wiki-Seiten vorhanden.</p>".to_string()
    } else {
        grouped
            .into_iter()
            .map(|(cat, mut cat_pages)| {
                cat_pages.sort_by(|a, b| a.meta.title.cmp(&b.meta.title));
                let items: Vec<String> = cat_pages
                    .iter()
                    .map(|p| format!(r#"<li><a href="{}">{}</a></li>"#, p.url, p.meta.title))
                    .collect();
                format!(
                    r#"<section class="home-section">
                        <h2>{}</h2>
                        <ul class="wiki-list">{}</ul>
                    </section>"#,
                    cat,
                    items.join("\n")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    };

    let body = format!("<h1>Wiki</h1>{}", body_content);
    fs::write(
        wiki_dir.join("index.html"),
        wrap_layout("Wiki", &body, sidebar_html, config),
    )
    .unwrap();
}

pub fn build_taxonomy_pages(
    out_dir: &Path,
    pages: &[Page],
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let mut by_cat: BTreeMap<String, Vec<&Page>> = BTreeMap::new();
    let mut by_tag: BTreeMap<String, Vec<&Page>> = BTreeMap::new();

    for page in pages {
        for cat in &page.meta.categories {
            by_cat.entry(cat.clone()).or_default().push(page);
        }
        for tag in &page.meta.tags {
            by_tag.entry(tag.clone()).or_default().push(page);
        }
    }

    for (name, cat_pages) in by_cat {
        let dir = out_dir.join("categories").join(slugify(&name));
        fs::create_dir_all(&dir).unwrap();

        let items: Vec<String> = cat_pages
            .iter()
            .map(|p| {
                format!(
                    r#"<li><span class="badge">{}</span> <a href="{}">{}</a></li>"#,
                    p.section, p.url, p.meta.title
                )
            })
            .collect();

        let body = format!("<h1>Kategorie: {}</h1><ul>{}</ul>", name, items.join("\n"));
        fs::write(
            dir.join("index.html"),
            wrap_layout(&name, &body, sidebar_html, config),
        )
        .unwrap();
    }

    for (name, tag_pages) in by_tag {
        let dir = out_dir.join("tags").join(slugify(&name));
        fs::create_dir_all(&dir).unwrap();

        let items: Vec<String> = tag_pages
            .iter()
            .map(|p| {
                format!(
                    r#"<li><span class="badge">{}</span> <a href="{}">{}</a></li>"#,
                    p.section, p.url, p.meta.title
                )
            })
            .collect();

        let body = format!("<h1>Tag: {}</h1><ul>{}</ul>", name, items.join("\n"));
        fs::write(
            dir.join("index.html"),
            wrap_layout(&name, &body, sidebar_html, config),
        )
        .unwrap();
    }
}

pub fn build_static_pages(
    site_dir: &Path,
    out_dir: &Path,
    valid_wiki_slugs: &HashSet<String>,
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let pages_dir = site_dir.join("content").join("pages");
    let mut built_slugs = HashSet::new();

    if pages_dir.exists() && pages_dir.is_dir() {
        for entry in WalkDir::new(&pages_dir).into_iter().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("md") {
                if let Some(slug) = path.file_stem().and_then(|s| s.to_str()) {
                    if slug == "home" {
                        continue;
                    }

                    let raw = fs::read_to_string(path).unwrap_or_default();
                    let (meta, md_body) = split_frontmatter(&raw);
                    let source_label = format!("pages/{}.md", slug);

                    let (processed_md, _) =
                        resolve_wikilinks(md_body, &source_label, valid_wiki_slugs);

                    let (html_content, toc) = render_markdown_with_toc(&processed_md);
                    let page_sidebar = prepend_toc_to_sidebar(sidebar_html, &toc);

                    let title = if meta.title.is_empty() {
                        slug.to_string()
                    } else {
                        meta.title
                    };

                    let target_dir = out_dir.join(slug);
                    fs::create_dir_all(&target_dir).unwrap();
                    let body = format!("<article><h1>{}</h1><hr>{}</article>", title, html_content);
                    fs::write(
                        target_dir.join("index.html"),
                        wrap_layout(&title, &body, &page_sidebar, config),
                    )
                    .unwrap();

                    built_slugs.insert(slug.to_string());
                }
            }
        }
    }

    for (slug, title) in [
        ("impressum", "Impressum"),
        ("datenschutz", "Datenschutzerklärung"),
    ] {
        if !built_slugs.contains(slug) {
            let target_dir = out_dir.join(slug);
            fs::create_dir_all(&target_dir).unwrap();
            let body = format!(
                "<article><h1>{}</h1><hr><p>Bitte lege <code>content/pages/{}.md</code> an, um diesen Text zu füllen.</p></article>",
                title, slug
            );
            fs::write(
                target_dir.join("index.html"),
                wrap_layout(title, &body, sidebar_html, config),
            )
            .unwrap();
        }
    }
}

pub fn build_tools_index_page(
    site_dir: &Path,
    out_dir: &Path,
    sidebar_html: &str,
    config: &SiteConfig,
) {
    let tools_src = site_dir.join("tools");
    let tools_out = out_dir.join("tools");
    fs::create_dir_all(&tools_out).unwrap();

    // (order, title, dir_name, description, category)
    let mut tool_entries: Vec<(i32, String, String, String, String)> = Vec::new();

    if tools_src.exists() && tools_src.is_dir() {
        for entry in fs::read_dir(&tools_src).unwrap().filter_map(|e| e.ok()) {
            let path = entry.path();
            if path.is_dir() && path.join("index.html").exists() {
                if let Some(dir_name) = path.file_name().and_then(|n| n.to_str()) {
                    let meta_path = path.join("tool.toml");
                    let meta: ToolMeta = if meta_path.exists() {
                        fs::read_to_string(&meta_path)
                            .ok()
                            .and_then(|raw| toml::from_str(&raw).ok())
                            .unwrap_or_default()
                    } else {
                        ToolMeta::default()
                    };

                    if meta.hidden {
                        continue;
                    }

                    let title = if meta.title.is_empty() {
                        dir_name.replace('-', " ").replace('_', " ")
                    } else {
                        meta.title
                    };

                    tool_entries.push((
                        meta.order,
                        title,
                        dir_name.to_string(),
                        meta.description,
                        meta.category,
                    ));
                }
            }
        }
    }

    tool_entries.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

    let list_html = if tool_entries.is_empty() {
        "<p>Noch keine Tools im Ordner <code>tools/</code> vorhanden.</p>".to_string()
    } else {
        let items: Vec<String> = tool_entries
            .iter()
            .map(|(_, title, dir, desc, cat)| {
                let cat_html = if cat.is_empty() {
                    String::new()
                } else {
                    format!(r#" <span class="cat">{}</span>"#, cat)
                };
                let desc_html = if desc.is_empty() {
                    String::new()
                } else {
                    format!(r#"<p class="tool-desc">{}</p>"#, desc)
                };
                format!(
                    r#"<li class="tool-item">
                        <a class="tool-title" href="/tools/{}/">{}</a>{}
                        {}
                    </li>"#,
                    dir, title, cat_html, desc_html
                )
            })
            .collect();
        format!(r#"<ul class="tool-list">{}</ul>"#, items.join("\n"))
    };

    let body = format!("<h1>Tools</h1>{}", list_html);
    fs::write(
        tools_out.join("index.html"),
        wrap_layout("Tools", &body, sidebar_html, config),
    )
    .unwrap();
}

pub fn sync_tools_layout(out_dir: &Path, config: &SiteConfig) {
    let tools_out = out_dir.join("tools");
    if !tools_out.exists() {
        return;
    }

    // let nav_links: Vec<String> = config
    //     .nav
    //     .iter()
    //     .map(|item| format!(r#"<a href="{}">{}</a>"#, item.url, item.label))
    //     .collect();
    let nav_html = render_header_html(config);
    // let nav_html = format!("<nav>\n        {}\n    </nav>", nav_links.join(" | "));

    let footer_html = r#"<footer>
        <hr>
        <p>
            <a href="/impressum/">Impressum</a> |
            <a href="/datenschutz/">Datenschutzerklärung</a>
        </p>
    </footer>"#;

    let nav_re = Regex::new(r"(?s)<nav\b[^>]*>.*?</nav>").unwrap();
    let footer_re = Regex::new(r"(?s)<footer\b[^>]*>.*?</footer>").unwrap();

    for entry in fs::read_dir(&tools_out).unwrap().filter_map(|e| e.ok()) {
        let index_path = entry.path().join("index.html");
        if index_path.exists() && index_path.is_file() {
            if let Ok(content) = fs::read_to_string(&index_path) {
                let mut updated = nav_re.replace(&content, nav_html.as_str()).to_string();
                updated = footer_re.replace(&updated, footer_html).to_string();
                if updated != content {
                    fs::write(&index_path, updated).unwrap();
                }
            }
        }
    }
}

fn render_header_html(config: &SiteConfig) -> String {
    let nav_links: Vec<String> = config
        .nav
        .iter()
        .map(|item| format!(r#"<a href="{}">{}</a>"#, item.url, item.label))
        .collect();
    let nav_html = nav_links.join(" | ");

    if config.logo.is_empty() {
        return format!("<nav>\n        {}\n    </nav>", nav_html);
    }

    if config.logo_style == "banner" {
        format!(
            r#"<header class="site-header site-header--banner">
        <a href="/" class="logo-link">
            <img src="{}" alt="{}" class="site-banner">
        </a>
        <nav>
            {}
        </nav>
    </header>"#,
            config.logo, config.title, nav_html
        )
    } else {
        format!(
            r#"<header class="site-header site-header--icon">
        <a href="/" class="logo-link">
            <img src="{}" alt="{}" class="site-logo">
        </a>
        <nav>
            {}
        </nav>
    </header>"#,
            config.logo, config.title, nav_html
        )
    }
}
