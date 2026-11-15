//! Lectura y escritura de archivos con detección de codificación y preservación de saltos de línea.

use encoding_rs::WINDOWS_1252;
use std::fs;
use std::path::Path;

const UTF8_BOM: &[u8] = &[0xEF, 0xBB, 0xBF];

/// Codificación detectada al abrir o guardar un archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DetectedEncoding {
    #[default]
    Utf8,
    Utf8Bom,
    Windows1252,
}

impl DetectedEncoding {
    /// Etiqueta legible para la barra de estado.
    pub fn label(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
            Self::Utf8Bom => "UTF-8 BOM",
            Self::Windows1252 => "Windows-1252",
        }
    }
}

/// Estilo de salto de línea original del archivo.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LineEnding {
    #[default]
    Lf,
    Crlf,
}

/// Contenido decodificado junto con sus metadatos de formato.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadedFile {
    pub content: String,
    pub encoding: DetectedEncoding,
    pub line_ending: LineEnding,
}

/// Detecta si el texto usa CRLF o LF.
pub fn detect_line_ending(text: &str) -> LineEnding {
    let crlf_count = text.matches("\r\n").count();
    if crlf_count == 0 {
        return LineEnding::Lf;
    }
    let total_lf = text.bytes().filter(|&b| b == b'\n').count();
    if crlf_count * 2 >= total_lf {
        LineEnding::Crlf
    } else {
        LineEnding::Lf
    }
}

/// Normaliza saltos de línea a `\n` para uso interno del editor.
pub fn normalize_to_lf(text: &str) -> String {
    if text.contains('\r') {
        text.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        text.to_string()
    }
}

/// Convierte saltos de línea al formato indicado (`LF` o `CRLF`) sin duplicar `\r`.
pub fn apply_line_ending(text: &str, ending: LineEnding) -> String {
    let lf = normalize_to_lf(text);
    match ending {
        LineEnding::Lf => lf,
        LineEnding::Crlf => lf.replace('\n', "\r\n"),
    }
}

/// Decodifica bytes detectando UTF-8 (con o sin BOM) y usando Windows-1252 como respaldo.
pub fn decode_bytes(bytes: &[u8]) -> LoadedFile {
    let (raw_text, encoding) = if let Some(rest) = bytes.strip_prefix(UTF8_BOM) {
        if let Ok(text) = std::str::from_utf8(rest) {
            (text.to_string(), DetectedEncoding::Utf8Bom)
        } else {
            let (decoded, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
            (decoded.into_owned(), DetectedEncoding::Windows1252)
        }
    } else if let Ok(text) = std::str::from_utf8(bytes) {
        (text.to_string(), DetectedEncoding::Utf8)
    } else {
        let (decoded, _) = WINDOWS_1252.decode_without_bom_handling(bytes);
        (decoded.into_owned(), DetectedEncoding::Windows1252)
    };

    let line_ending = detect_line_ending(&raw_text);
    let content = normalize_to_lf(&raw_text);

    LoadedFile {
        content,
        encoding,
        line_ending,
    }
}

/// Codifica texto preservando saltos de línea y codificación; actualiza a UTF-8 si hay caracteres no representables en Windows-1252.
pub fn encode_text(
    text: &str,
    line_ending: LineEnding,
    encoding: DetectedEncoding,
) -> (Vec<u8>, DetectedEncoding) {
    let prepared = apply_line_ending(text, line_ending);

    match encoding {
        DetectedEncoding::Utf8 => (prepared.into_bytes(), DetectedEncoding::Utf8),
        DetectedEncoding::Utf8Bom => {
            let mut out = Vec::with_capacity(UTF8_BOM.len() + prepared.len());
            out.extend_from_slice(UTF8_BOM);
            out.extend_from_slice(prepared.as_bytes());
            (out, DetectedEncoding::Utf8Bom)
        }
        DetectedEncoding::Windows1252 => {
            let (cow, _, had_unmappable) = WINDOWS_1252.encode(&prepared);
            if had_unmappable {
                (prepared.into_bytes(), DetectedEncoding::Utf8)
            } else {
                (cow.into_owned(), DetectedEncoding::Windows1252)
            }
        }
    }
}

/// Si guardar `text` en `encoding` obligaría a pasar a UTF-8, devuelve el primer carácter
/// que no existe en Windows-1252 (para explicarle al usuario por qué cambia).
pub fn char_forcing_utf8(text: &str, encoding: DetectedEncoding) -> Option<char> {
    if encoding != DetectedEncoding::Windows1252 {
        return None;
    }
    let (_, _, had_unmappable) = WINDOWS_1252.encode(text);
    if !had_unmappable {
        return None;
    }
    let mut buf = [0u8; 4];
    text.chars()
        .find(|c| WINDOWS_1252.encode(c.encode_utf8(&mut buf)).2)
}

/// Lee un archivo desde disco sin usar `unwrap()`.
pub fn load_file(path: &Path) -> Result<LoadedFile, String> {
    let bytes =
        fs::read(path).map_err(|err| format!("Error al leer '{}': {err}", path.display()))?;
    Ok(decode_bytes(&bytes))
}

/// Guarda un archivo en disco preservando saltos de línea y codificación.
pub fn save_file(
    path: &Path,
    text: &str,
    line_ending: LineEnding,
    encoding: DetectedEncoding,
) -> Result<DetectedEncoding, String> {
    let (bytes, final_encoding) = encode_text(text, line_ending, encoding);
    fs::write(path, bytes)
        .map_err(|err| format!("Error al guardar '{}': {err}", path.display()))?;
    Ok(final_encoding)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_utf8_without_bom() {
        let data = "Hola mundo\nLínea dos".as_bytes();
        let loaded = decode_bytes(data);
        assert_eq!(loaded.encoding, DetectedEncoding::Utf8);
        assert_eq!(loaded.line_ending, LineEnding::Lf);
        assert_eq!(loaded.content, "Hola mundo\nLínea dos");
    }

    #[test]
    fn detects_utf8_with_bom() {
        let mut data = UTF8_BOM.to_vec();
        data.extend_from_slice("Título\r\nCuerpo".as_bytes());
        let loaded = decode_bytes(&data);
        assert_eq!(loaded.encoding, DetectedEncoding::Utf8Bom);
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        assert_eq!(loaded.content, "Título\nCuerpo");
    }

    #[test]
    fn falls_back_to_windows_1252() {
        // "Café €" en Windows-1252: 'C','a','f',0xE9,' ',0x80
        let data = [b'C', b'a', b'f', 0xE9, b' ', 0x80];
        let loaded = decode_bytes(&data);
        assert_eq!(loaded.encoding, DetectedEncoding::Windows1252);
        assert_eq!(loaded.content, "Café €");
    }

    #[test]
    fn preserves_crlf_and_lf_on_roundtrip() {
        let crlf_bytes = b"uno\r\ndos\r\ntres";
        let loaded = decode_bytes(crlf_bytes);
        assert_eq!(loaded.line_ending, LineEnding::Crlf);
        assert_eq!(loaded.content, "uno\ndos\ntres");

        let (encoded, _) = encode_text(&loaded.content, loaded.line_ending, loaded.encoding);
        assert_eq!(encoded, crlf_bytes);

        let lf_bytes = b"uno\ndos\ntres";
        let loaded_lf = decode_bytes(lf_bytes);
        assert_eq!(loaded_lf.line_ending, LineEnding::Lf);
        let (encoded_lf, _) =
            encode_text(&loaded_lf.content, loaded_lf.line_ending, loaded_lf.encoding);
        assert_eq!(encoded_lf, lf_bytes);
    }

    #[test]
    fn finds_char_that_forces_utf8_only_for_windows1252() {
        assert_eq!(
            char_forcing_utf8("Café € ok", DetectedEncoding::Windows1252),
            None
        );
        assert_eq!(
            char_forcing_utf8("Café → 🦀", DetectedEncoding::Windows1252),
            Some('→')
        );
        assert_eq!(char_forcing_utf8("🦀", DetectedEncoding::Utf8), None);
        assert_eq!(char_forcing_utf8("🦀", DetectedEncoding::Utf8Bom), None);
    }

    #[test]
    fn upgrades_windows1252_to_utf8_if_unicode_added() {
        let (encoded, final_enc) =
            encode_text("Hola 🦀", LineEnding::Lf, DetectedEncoding::Windows1252);
        assert_eq!(final_enc, DetectedEncoding::Utf8);
        assert_eq!(encoded, "Hola 🦀".as_bytes());
    }
}
