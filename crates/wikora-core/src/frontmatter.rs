//! Separação entre o frontmatter YAML e o corpo Markdown.

use crate::error::Error;

/// Divide o texto em `(yaml, corpo)`. O frontmatter fica entre duas linhas `---`.
pub fn split(text: &str) -> Result<(&str, &str), Error> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut lines = text.split_inclusive('\n');
    let first = lines.next().ok_or(Error::MissingFrontmatter)?;
    if first.trim_end() != "---" {
        return Err(Error::MissingFrontmatter);
    }
    let yaml_start = first.len();
    let mut pos = yaml_start;
    for line in lines {
        if line.trim_end() == "---" {
            return Ok((&text[yaml_start..pos], &text[pos + line.len()..]));
        }
        pos += line.len();
    }
    Err(Error::UnterminatedFrontmatter)
}

/// Troca o corpo de uma nota mantendo o frontmatter exatamente como está (sem regravar o YAML).
pub fn replace_body(text: &str, new_body: &str) -> Result<String, Error> {
    let (_, body) = split(text)?;
    let offset = body.as_ptr() as usize - text.as_ptr() as usize;
    let mut new_body = new_body.to_string();
    if !new_body.starts_with('\n') {
        new_body.insert(0, '\n');
    }
    if !new_body.ends_with('\n') {
        new_body.push('\n');
    }
    Ok(format!("{}{new_body}", &text[..offset]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn divide_yaml_e_corpo() {
        let (y, b) = split("---\na: 1\nb: 2\n---\n\n# Oi\n").unwrap();
        assert_eq!(y, "a: 1\nb: 2\n");
        assert_eq!(b, "\n# Oi\n");
    }

    #[test]
    fn aceita_crlf_e_bom() {
        let (y, b) = split("\u{feff}---\r\na: 1\r\n---\r\ncorpo").unwrap();
        assert_eq!(y, "a: 1\r\n");
        assert_eq!(b, "corpo");
    }

    #[test]
    fn corpo_pode_ter_linhas_tracejadas() {
        let (_, b) = split("---\na: 1\n---\ntexto\n---\noutro\n").unwrap();
        assert_eq!(b, "texto\n---\noutro\n");
    }

    #[test]
    fn troca_o_corpo_sem_mexer_no_frontmatter() {
        let t = "---\ntags: [a, b]\n---\n\nvelho\n";
        assert_eq!(replace_body(t, "novo").unwrap(), "---\ntags: [a, b]\n---\n\nnovo\n");
        assert!(replace_body("sem frontmatter", "x").is_err());
    }

    #[test]
    fn erros() {
        assert!(matches!(split("sem frontmatter"), Err(Error::MissingFrontmatter)));
        assert!(matches!(split(""), Err(Error::MissingFrontmatter)));
        assert!(matches!(split("---\na: 1\n"), Err(Error::UnterminatedFrontmatter)));
    }
}
