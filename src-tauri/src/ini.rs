//! Editor de arquivos `chave = valor` que preserva comentários, BOM e quebras de linha.

use std::io;
use std::path::Path;

pub struct IniFile {
    lines: Vec<String>,
    crlf: bool,
    bom: bool,
}

impl IniFile {
    pub fn parse(text: &str) -> IniFile {
        let (bom, body) = match text.strip_prefix('\u{feff}') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let crlf = body.contains("\r\n");
        let lines = body.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l).to_owned()).collect();
        IniFile { lines, crlf, bom }
    }

    /// Índice da primeira linha não comentada `key = ...` (espaços tolerados).
    fn find(&self, key: &str) -> Option<usize> {
        self.lines.iter().position(|l| {
            let t = l.trim_start();
            !t.starts_with(';') && !t.starts_with('#') && t.split_once('=').is_some_and(|(k, _)| k.trim() == key)
        })
    }

    pub fn load(path: &Path) -> io::Result<IniFile> {
        Ok(Self::parse(&std::fs::read_to_string(path)?))
    }

    pub fn get(&self, key: &str) -> Option<String> {
        let line = &self.lines[self.find(key)?];
        line.split_once('=').map(|(_, v)| v.trim().to_owned())
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let line = format!("{key} = {value}");
        match self.find(key) {
            Some(i) => self.lines[i] = line,
            // Texto terminado em quebra de linha tem um último elemento vazio: insere antes dele.
            None if self.lines.last().is_some_and(String::is_empty) => {
                let at = self.lines.len() - 1;
                self.lines.insert(at, line);
            }
            None => self.lines.push(line),
        }
    }

    pub fn render(&self) -> String {
        let eol = if self.crlf { "\r\n" } else { "\n" };
        let body = self.lines.join(eol);
        if self.bom { format!("\u{feff}{body}") } else { body }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        std::fs::write(path, self.render())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edit(text: &str, key: &str, value: &str) -> String {
        let mut f = IniFile::parse(text);
        f.set(key, value);
        f.render()
    }

    #[test]
    fn set_replaces_value_keeps_comments() {
        assert_eq!(edit("; c\nframe_rate = default\n", "frame_rate", "30"), "; c\nframe_rate = 30\n");
    }

    #[test]
    fn set_appends_missing_key() {
        assert_eq!(edit("a = 1\n", "b", "2"), "a = 1\nb = 2\n");
    }

    #[test]
    fn keeps_crlf_and_bom() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("x.ini");
        std::fs::write(&p, b"\xEF\xBB\xBF; c\r\nframe_rate = default\r\n").unwrap();
        let mut f = IniFile::load(&p).unwrap();
        f.set("frame_rate", "30");
        f.save(&p).unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"\xEF\xBB\xBF; c\r\nframe_rate = 30\r\n");
    }

    #[test]
    fn ignores_commented_key() {
        let f = IniFile::parse("; frame_rate = 40\nframe_rate = 30\n");
        assert_eq!(f.get("frame_rate").as_deref(), Some("30"));
    }

    #[test]
    fn tolerates_spacing_and_keeps_line_without_trailing_newline() {
        assert_eq!(edit("xess_fg=2", "xess_fg", "off"), "xess_fg = off");
    }
}
