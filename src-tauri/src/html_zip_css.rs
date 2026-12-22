use cssparser::{ParseError, Parser, ParserInput, Token};
use std::ops::Range;

const MAX_IMPORT_DEPTH: usize = 16;
const MAX_BLOCK_DEPTH: usize = 128;

type ImageResolver<'a> = dyn FnMut(&str, &str) -> Result<String, String> + 'a;
type StyleResolver<'a> = dyn FnMut(&str, &str) -> Result<(String, String), String> + 'a;

struct Rewriter<'a> {
    image: &'a mut ImageResolver<'a>,
    stylesheet: &'a mut StyleResolver<'a>,
    max_output: usize,
    stack: Vec<String>,
}

struct Edit {
    range: Range<usize>,
    replacement: String,
}

pub(crate) fn inline_styles(
    css: &str,
    source_path: &str,
    max_output: usize,
    mut image: impl FnMut(&str, &str) -> Result<String, String>,
    mut stylesheet: impl FnMut(&str, &str) -> Result<(String, String), String>,
) -> Result<String, String> {
    Rewriter {
        image: &mut image,
        stylesheet: &mut stylesheet,
        max_output,
        stack: Vec::new(),
    }
    .rewrite(css, source_path)
}

fn check_style_text(css: &str) -> Result<(), String> {
    if css
        .as_bytes()
        .windows(7)
        .any(|w| w.eq_ignore_ascii_case(b"</style"))
    {
        return Err("CSS contains unsafe closing style markup.".into());
    }
    Ok(())
}

fn css_string(value: &str) -> String {
    let mut result = String::from("\"");
    for ch in value.chars() {
        match ch {
            '"' | '\\' => {
                result.push('\\');
                result.push(ch);
            }
            '\n' | '\r' | '\u{c}' | '\0' => {
                use std::fmt::Write;
                let _ = write!(result, "\\{:x} ", ch as u32);
            }
            _ => result.push(ch),
        }
    }
    result.push('"');
    result
}

fn ends_url(raw: &str) -> bool {
    let Some(prefix) = raw.strip_suffix(')') else {
        return false;
    };
    prefix
        .bytes()
        .rev()
        .take_while(|byte| *byte == b'\\')
        .count()
        % 2
        == 0
}

impl Rewriter<'_> {
    fn rewrite(&mut self, css: &str, path: &str) -> Result<String, String> {
        check_style_text(css)?;
        if self.stack.len() >= MAX_IMPORT_DEPTH || self.stack.iter().any(|p| p == path) {
            return Err(format!("CSS import cycle or depth limit at {path}."));
        }
        self.stack.push(path.to_owned());
        let result = (|| {
            let mut input = ParserInput::new(css);
            let mut parser = Parser::new(&mut input);
            let mut edits = Vec::new();
            let mut replacement_bytes = 0usize;
            self.scan(
                &mut parser,
                path,
                0,
                false,
                &mut edits,
                &mut replacement_bytes,
            )
            .map_err(|e| match e.kind {
                cssparser::ParseErrorKind::Custom(message) => message,
                _ => format!("Malformed CSS in {path}."),
            })?;
            let mut output = String::new();
            let mut cursor = 0;
            for edit in edits {
                append_bounded(&mut output, &css[cursor..edit.range.start], self.max_output)?;
                append_bounded(&mut output, &edit.replacement, self.max_output)?;
                cursor = edit.range.end;
            }
            append_bounded(&mut output, &css[cursor..], self.max_output)?;
            check_style_text(&output)?;
            Ok(output)
        })();
        self.stack.pop();
        result
    }

    fn resource(&mut self, path: &str, url: &str) -> Result<String, String> {
        if url.starts_with('#') && url.len() > 1 && !url.chars().any(char::is_control) {
            return Ok(format!("url({})", css_string(url)));
        }
        let data = (self.image)(path, url)?;
        // The resolver supplies validated image data. Keep the result inside a CSS string.
        if !data.starts_with("data:image/") {
            return Err(format!("Invalid embedded CSS image in {path}."));
        }
        Ok(format!("url({})", css_string(&data)))
    }

    fn scan<'i>(
        &mut self,
        parser: &mut Parser<'i, '_>,
        path: &str,
        depth: usize,
        image_set: bool,
        edits: &mut Vec<Edit>,
        replacement_bytes: &mut usize,
    ) -> Result<(), ParseError<'i, String>> {
        if depth > MAX_BLOCK_DEPTH {
            return Err(parser.new_custom_error("CSS nesting limit exceeded.".to_owned()));
        }
        loop {
            let state = parser.state();
            let start = parser.position();
            let token = match parser.next_including_whitespace_and_comments() {
                Ok(token) => token.clone(),
                Err(_) => break,
            };
            let mut replacement = None;
            match token {
                Token::AtKeyword(name) if name.eq_ignore_ascii_case("import") => {
                    if depth != 0 {
                        return Err(parser
                            .new_custom_error("Nested CSS imports are unsupported.".to_owned()));
                    }
                    let url = parser.expect_url_or_string().map_err(ParseError::from)?;
                    if parser.expect_semicolon().is_err() {
                        return Err(parser.new_custom_error(
                            "Qualified or malformed CSS imports are unsupported.".to_owned(),
                        ));
                    }
                    let (import_path, imported) =
                        (self.stylesheet)(path, &url).map_err(|e| parser.new_custom_error(e))?;
                    replacement = Some(
                        self.rewrite(&imported, &import_path)
                            .map_err(|e| parser.new_custom_error(e))?,
                    );
                }
                Token::UnquotedUrl(_) => {
                    parser.reset(&state);
                    let url = parser.expect_url().map_err(ParseError::from)?;
                    if !ends_url(parser.slice_from(start)) {
                        return Err(parser.new_custom_error("Unterminated CSS URL.".to_owned()));
                    }
                    replacement = Some(
                        self.resource(path, &url)
                            .map_err(|e| parser.new_custom_error(e))?,
                    );
                }
                Token::Function(ref name) if name.eq_ignore_ascii_case("url") => {
                    parser.reset(&state);
                    let url = parser.expect_url().map_err(ParseError::from)?;
                    if !ends_url(parser.slice_from(start)) {
                        return Err(parser.new_custom_error("Unterminated CSS URL.".to_owned()));
                    }
                    replacement = Some(
                        self.resource(path, &url)
                            .map_err(|e| parser.new_custom_error(e))?,
                    );
                }
                Token::QuotedString(value) if image_set => {
                    replacement = Some(
                        self.resource(path, &value)
                            .map_err(|e| parser.new_custom_error(e))?,
                    );
                }
                Token::Function(ref name)
                    if name.eq_ignore_ascii_case("src")
                        || (image_set
                            && (name.eq_ignore_ascii_case("var")
                                || name.eq_ignore_ascii_case("attr"))) =>
                {
                    return Err(parser
                        .new_custom_error("Dynamic CSS image URLs are unsupported.".to_owned()));
                }
                Token::Function(name) => {
                    let is_image_set = name.eq_ignore_ascii_case("image-set")
                        || name.eq_ignore_ascii_case("-webkit-image-set")
                        || name.eq_ignore_ascii_case("image");
                    parser.parse_nested_block(|nested| {
                        self.scan(
                            nested,
                            path,
                            depth + 1,
                            is_image_set,
                            edits,
                            replacement_bytes,
                        )
                    })?;
                }
                Token::ParenthesisBlock | Token::SquareBracketBlock | Token::CurlyBracketBlock => {
                    parser.parse_nested_block(|nested| {
                        self.scan(nested, path, depth + 1, false, edits, replacement_bytes)
                    })?;
                }
                Token::BadUrl(_)
                | Token::BadString(_)
                | Token::CloseParenthesis
                | Token::CloseSquareBracket
                | Token::CloseCurlyBracket => {
                    return Err(parser
                        .new_custom_error(format!("Malformed CSS resource or block in {path}.")));
                }
                _ => {}
            }
            if let Some(replacement) = replacement {
                *replacement_bytes = replacement_bytes
                    .checked_add(replacement.len())
                    .filter(|size| *size <= self.max_output)
                    .ok_or_else(|| {
                        parser.new_custom_error("Embedded CSS exceeds the size limit.".to_owned())
                    })?;
                edits.push(Edit {
                    range: start.byte_index()..parser.position().byte_index(),
                    replacement,
                });
            }
        }
        Ok(())
    }
}

fn append_bounded(output: &mut String, value: &str, limit: usize) -> Result<(), String> {
    if value.len() > limit.saturating_sub(output.len()) {
        return Err("Embedded CSS exceeds the size limit.".into());
    }
    output.push_str(value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rewrite(css: &str, limit: usize) -> Result<String, String> {
        inline_styles(
            css,
            "site/css/main.css",
            limit,
            |path, url| {
                if url.contains("://") || url == "missing.png" {
                    return Err(format!("Missing or external image: {url}"));
                }
                Ok(format!(
                    "data:image/png;base64,{}",
                    if path == "site/css/nested/theme.css" {
                        "TkVTVEVE"
                    } else {
                        "SU1H"
                    }
                ))
            },
            |path, url| match (path, url) {
                ("site/css/main.css", "nested/theme.css") => Ok((
                    "site/css/nested/theme.css".into(),
                    ".theme { background: url(../tile.png) }".into(),
                )),
                (_, "cycle.css") => Ok(("site/css/main.css".into(), "@import 'cycle.css';".into())),
                _ => Err(format!("Missing or external stylesheet: {url}")),
            },
        )
    }

    #[test]
    fn preserves_layout_and_rewrites_resources() {
        let css = r#"/* url(no.png) */ @media (min-width: 20px) {
            .a { content: "url(keep.png)"; color: red;
            background: linear-gradient(red, blue), url("photo.png");
            mask: url(#clip); }
        }"#;
        let result = rewrite(css, 4096).unwrap();
        assert!(result.contains("/* url(no.png) */"));
        assert!(result.contains(r#"content: "url(keep.png)"; color: red;"#));
        assert!(result.contains("@media (min-width: 20px)"));
        assert!(result.contains(r#"url("data:image/png;base64,SU1H")"#));
        assert!(result.contains(r##"url("#clip")"##));
    }

    #[test]
    fn resolves_imports_and_image_sets() {
        let result = rewrite(
            r#"@import url("nested/theme.css"); .a { background: image-set("a.png" 1x, url(b.png) 2x type("image/png")); }"#,
            4096,
        ).unwrap();
        assert!(result.contains("data:image/png;base64,TkVTVEVE"));
        assert!(result.contains(r#"type("image/png")"#));
        assert_eq!(result.matches("data:image/png;base64,SU1H").count(), 2);
        assert!(!result.contains("@import"));
    }

    #[test]
    fn handles_css_escapes() {
        let result = rewrite(r#".a { background: u\72l(photo\2e png) }"#, 4096).unwrap();
        assert!(result.contains("data:image/png;base64,SU1H"));
    }

    #[test]
    fn rejects_unsafe_or_unsupported_resources() {
        for css in [
            ".a { background: url(https://example.com/a.png) }",
            ".a { background: url(missing.png) }",
            ".a { background: url(bad file.png) }",
            ".a { background: url(\"file.png\" extra) }",
            ".a { background: url(file.png",
            ".a { background: src('https://example.com/a.png') }",
            ".a { --x: 'https://example.com/a.png'; background: image-set(var(--x)) }",
            "@import 'nested/theme.css' screen;",
            "@import 'nested/theme.css' layer(foo);",
            "@import 'cycle.css';",
            "@media print { @import 'nested/theme.css'; }",
            "/* </StYlE><script> */",
        ] {
            assert!(rewrite(css, 4096).is_err(), "{css}");
        }
    }

    #[test]
    fn enforces_output_limit() {
        assert!(rewrite(".a { background: url(a.png) }", 20).is_err());
        assert!(rewrite("@import 'nested/theme.css';", 20).is_err());
        assert!(rewrite(".a { color: red }", 100).is_ok());
    }
}
