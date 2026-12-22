use crate::{document::MAX_HTML, export, html_zip::Bundle, html_zip_css::inline_styles};
use scraper::{node::Text, Html, Node, Selector};
use std::cell::Cell;

fn add_size(total: &Cell<usize>, size: usize) -> Result<(), String> {
    let next = total.get().checked_add(size).ok_or("HTML size overflow.")?;
    if next > MAX_HTML {
        return Err("The embedded HTML exceeds the 8 MiB limit.".into());
    }
    total.set(next);
    Ok(())
}

pub(crate) fn normalize(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let bundle = Bundle::from_zip(bytes)?;
    let entry = bundle.entry_path();
    let source = bundle.file(entry)?;
    if source.len() > MAX_HTML {
        return Err("index.html exceeds the 8 MiB limit.".into());
    }
    let source = std::str::from_utf8(source).map_err(|_| "Save index.html as UTF-8.")?;
    let lower = source.to_ascii_lowercase();
    if ![
        "<!doctype html",
        "<html",
        "<body",
        "<div",
        "<p",
        "<h1",
        "<main",
        "<section",
    ]
    .iter()
    .any(|marker| lower.contains(marker))
    {
        return Err("index.html must contain HTML document markup.".into());
    }
    let mut html = Html::parse_document(source);
    let selector = Selector::parse("*").expect("static selector");
    let ids: Vec<_> = html.select(&selector).map(|element| element.id()).collect();
    let image_bytes = Cell::new(0);
    let generated = Cell::new(0);
    let image = |path: &str, reference: &str| {
        let remaining = MAX_HTML - image_bytes.get();
        let reference = reference.trim();
        if reference
            .get(..5)
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("data:"))
        {
            if reference.len() > remaining {
                return Err("Embedded images exceed the 8 MiB HTML limit.".into());
            }
        } else {
            let resolved = bundle.resolve(path, reference)?;
            let size = bundle.file(&resolved)?.len().div_ceil(3) * 4 + 32;
            if size > remaining {
                return Err("Embedded images exceed the 8 MiB HTML limit.".into());
            }
        }
        let url = bundle.image_url(path, reference)?;
        add_size(&image_bytes, url.len())?;
        Ok(url)
    };
    let stylesheet = |path: &str, reference: &str| {
        let resolved = bundle.resolve(path, reference)?;
        if !resolved.to_ascii_lowercase().ends_with(".css") {
            return Err(format!("Expected a local CSS stylesheet: {reference}"));
        }
        let bytes = bundle.file(&resolved)?;
        if bytes.len() > MAX_HTML {
            return Err(format!("Stylesheet exceeds 8 MiB: {resolved}"));
        }
        let css = std::str::from_utf8(bytes)
            .map_err(|_| format!("Save {resolved} as UTF-8."))?
            .to_owned();
        Ok((resolved, css))
    };
    for id in ids {
        let node = html.tree.get(id).ok_or("Invalid HTML node.")?;
        let Some(element) = node.value().as_element() else {
            continue;
        };
        let name = element.name().to_owned();
        let attrs: Vec<_> = element
            .attrs()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        let attr = |key: &str| {
            attrs
                .iter()
                .find(|(k, _)| k == key)
                .map(|(_, v)| v.as_str())
        };
        for (key, _) in &attrs {
            if matches!(
                key.as_str(),
                "poster" | "srcset" | "background" | "ping" | "action" | "formaction"
            ) || (key == "src" && name != "img")
                || (key == "href" && name != "a" && name != "link")
            {
                return Err(format!("Unsupported resource attribute {key} on <{name}>."));
            }
        }
        let mut updates = Vec::new();
        if name == "img" {
            let src = attr("src").ok_or("An <img> needs a local src.")?;
            let url = image(entry, src)?;
            add_size(&generated, url.len())?;
            updates.push(("src", url));
        }
        if let Some(style) = attr("style") {
            let css = inline_styles(style, entry, MAX_HTML - generated.get(), image, stylesheet)?;
            add_size(&generated, css.len())?;
            updates.push(("style", css));
        }
        let css = if name == "link" {
            if !attr("rel").is_some_and(|rel| rel.trim().eq_ignore_ascii_case("stylesheet"))
                || attr("type").is_some_and(|t| !t.eq_ignore_ascii_case("text/css"))
            {
                return Err("Only local stylesheet links are supported in ZIP pages.".into());
            }
            let href = attr("href").ok_or("Stylesheet link is missing href.")?;
            let (path, css) = stylesheet(entry, href)?;
            Some(inline_styles(
                &css,
                &path,
                MAX_HTML - generated.get(),
                image,
                stylesheet,
            )?)
        } else if name == "style" {
            let css: String = node
                .children()
                .filter_map(|child| child.value().as_text())
                .map(|text| text.text.as_ref())
                .collect();
            Some(inline_styles(
                &css,
                entry,
                MAX_HTML - generated.get(),
                image,
                stylesheet,
            )?)
        } else {
            None
        };
        if let Some(css) = &css {
            add_size(&generated, css.len())?;
        }
        let mut node = html.tree.get_mut(id).ok_or("Invalid HTML node.")?;
        if let Node::Element(element) = node.value() {
            if name == "link" {
                element.name.local = "style".into();
                element
                    .attrs
                    .retain(|(key, _)| !matches!(key.local.as_ref(), "rel" | "href" | "type"));
            }
            for (key, value) in updates {
                if let Some((_, current)) = element
                    .attrs
                    .iter_mut()
                    .find(|(k, _)| k.local.as_ref() == key)
                {
                    *current = value.into();
                }
            }
        }
        if let Some(css) = css {
            if name == "style" {
                while let Some(mut child) = node.first_child() {
                    child.detach();
                }
            }
            node.append(Node::Text(Text { text: css.into() }));
        }
    }
    let output = html.html();
    export::validate_html(output.as_bytes())?;
    Ok(output.into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::{engine::general_purpose::STANDARD, Engine};
    use std::io::{Cursor, Write};
    use zip::{write::SimpleFileOptions, ZipWriter};

    fn archive(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, data) in files {
            writer
                .start_file(*name, SimpleFileOptions::default())
                .unwrap();
            writer.write_all(data).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn gif() -> Vec<u8> {
        STANDARD
            .decode("R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==")
            .unwrap()
    }

    #[test]
    fn embeds_nested_resources_in_order() {
        let gif = gif();
        let zip = archive(&[
            ("site/index.html", br##"<!doctype html><html><head><link rel="stylesheet" href="css/main.css" media="screen"><style>p {color: blue}</style><link rel="stylesheet" href="css/end.css"></head><body><p style="background:url(img/a.gif)"><img src="img/a.gif"><a href="#top">Top</a></p></body></html>"##),
            ("site/css/main.css", b"@import 'nested/theme.css'; .first {background:url(../img/a.gif)}"),
            ("site/css/nested/theme.css", b".theme {background:url(../../img/a.gif)}"),
            ("site/css/end.css", b".last {color:red}"),
            ("site/img/a.gif", &gif),
        ]);
        let output = String::from_utf8(normalize(&zip).unwrap()).unwrap();
        assert!(output.starts_with("<!DOCTYPE html>") || output.starts_with("<!doctype html>"));
        assert!(output.contains("media=\"screen\""));
        assert!(output.find(".theme").unwrap() < output.find(".first").unwrap());
        assert!(output.find(".first").unwrap() < output.find("color: blue").unwrap());
        assert!(output.find("color: blue").unwrap() < output.find(".last").unwrap());
        assert!(output.matches("data:image/gif;base64,").count() >= 4);
        assert!(!output.contains("<link"));
        assert!(output.contains("href=\"#top\""));
    }

    #[test]
    fn rejects_invalid_and_active_pages() {
        for source in [
            "",
            "plain text",
            "<p><script>bad()</script></p>",
            "<p onclick='bad()'>x</p>",
            "<link rel=stylesheet href=style.css onload='bad()'><p>x</p>",
            "<p><img src='https://example.com/a.gif'></p>",
            "<p><img src='missing.gif'></p>",
            "<p><a href='other.html'>next</a></p>",
            "<p><img src='../outside.gif'></p>",
            "<p style='background:url(https://example.com/a.gif)'>x</p>",
        ] {
            let zip = archive(&[
                ("index.html", source.as_bytes()),
                ("style.css", b"p {color:red}"),
            ]);
            assert!(normalize(&zip).is_err(), "{source}");
        }
    }

    #[test]
    fn limits_repeated_embeds() {
        let mut image = gif();
        image.resize(512 * 1024, 0);
        let page = format!("<p>{}</p>", "<img src='a.gif'>".repeat(16));
        let zip = archive(&[("index.html", page.as_bytes()), ("a.gif", &image)]);
        assert!(normalize(&zip).is_err());
    }

    #[test]
    fn combined_round_trip_preserves_views() {
        use lopdf::{dictionary, Document};
        let zip = archive(&[("index.html", b"<!doctype html><p>Portfolio</p>")]);
        let html = normalize(&zip).unwrap();
        let jpeg = crate::feasibility::fixture_jpeg().unwrap();
        let mut pdf = Document::with_version("1.7");
        let pages = pdf.new_object_id();
        let page = pdf.add_object(dictionary! {
            "Type" => "Page", "Parent" => pages,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()]
        });
        pdf.objects.insert(
            pages,
            dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1
            }
            .into(),
        );
        let catalog = pdf.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages });
        pdf.trailer.set("Root", catalog);
        let mut pdf_bytes = Vec::new();
        pdf.save_to(&mut pdf_bytes).unwrap();
        let combined =
            export::prepare(&jpeg, &pdf_bytes, &html, export::ExportSettings::default()).unwrap();
        let recovered = export::unpack(&combined.bytes).unwrap();
        assert_eq!(recovered.jpeg, jpeg);
        assert_eq!(recovered.html, html);
        assert_eq!(
            Document::load_mem(&recovered.pdf)
                .unwrap()
                .get_pages()
                .len(),
            1
        );
        assert!(crate::load_file(std::path::Path::new("page.html"), b"<p>Standalone</p>").is_ok());
        assert!(crate::load_file(std::path::Path::new("site.zip"), &zip).is_err());
    }
}
