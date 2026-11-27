//! A forgiving XML event list for Word and EPUB files: element names without their prefixes, attributes by their full
//! name, text with character references and common HTML entities resolved (EPUB files often use `&nbsp;` and the like,
//! which plain XML does not define).

use quick_xml::events::Event;
use quick_xml::Reader;

#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    Start { name: String, attrs: Vec<(String, String)> },
    End { name: String },
    /// An element with no content (`<br/>`): a start immediately followed by its end.
    Empty { name: String, attrs: Vec<(String, String)> },
    Text(String),
}

fn local(qname: &str) -> String {
    qname.rsplit(':').next().unwrap_or("").to_string()
}

fn entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{00A0}",
        "ensp" => "\u{2002}",
        "emsp" => "\u{2003}",
        "thinsp" => "\u{2009}",
        "shy" => "\u{00AD}",
        "mdash" => "\u{2014}",
        "ndash" => "\u{2013}",
        "hellip" => "\u{2026}",
        "lsquo" => "\u{2018}",
        "rsquo" => "\u{2019}",
        "ldquo" => "\u{201C}",
        "rdquo" => "\u{201D}",
        "laquo" => "\u{00AB}",
        "raquo" => "\u{00BB}",
        "bull" => "\u{2022}",
        "middot" => "\u{00B7}",
        "copy" => "\u{00A9}",
        "reg" => "\u{00AE}",
        "trade" => "\u{2122}",
        "sect" => "\u{00A7}",
        "deg" => "\u{00B0}",
        "eacute" => "é",
        "egrave" => "è",
        "ecirc" => "ê",
        "euml" => "ë",
        "aacute" => "á",
        "agrave" => "à",
        "acirc" => "â",
        "auml" => "ä",
        "iacute" => "í",
        "iuml" => "ï",
        "oacute" => "ó",
        "ouml" => "ö",
        "uacute" => "ú",
        "uuml" => "ü",
        "ntilde" => "ñ",
        "ccedil" => "ç",
        "szlig" => "ß",
        "Eacute" => "É",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        _ => return None,
    })
}

/// Reads every event of a document. Fails only on XML too broken to follow.
pub fn events(bytes: &[u8]) -> Result<Vec<Ev>, String> {
    let mut r = Reader::from_reader(bytes);
    {
        let c = r.config_mut();
        c.trim_text(false);
        c.check_end_names = false;
        c.allow_dangling_amp = true;
    }
    let mut out = Vec::new();
    let mut buf = Vec::new();
    let attrs = |e: &quick_xml::events::BytesStart| -> Vec<(String, String)> {
        e.attributes()
            .flatten()
            .map(|a| {
                let key = a.key.as_ref().to_string();
                let value = a.normalized_value(quick_xml::XmlVersion::Implicit1_0).map(|v| v.into_owned()).unwrap_or_else(|_| a.value.to_string());
                (key, value)
            })
            .collect()
    };
    loop {
        match r.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => out.push(Ev::Start { name: local(e.name().as_ref()), attrs: attrs(&e) }),
            Ok(Event::Empty(e)) => out.push(Ev::Empty { name: local(e.name().as_ref()), attrs: attrs(&e) }),
            Ok(Event::End(e)) => out.push(Ev::End { name: local(e.name().as_ref()) }),
            Ok(Event::Text(t)) => out.push(Ev::Text(t.xml10_content().into_owned())),
            Ok(Event::CData(t)) => out.push(Ev::Text(t.as_ref().to_string())),
            Ok(Event::GeneralRef(r)) => {
                let text = match r.resolve_char_ref() {
                    Ok(Some(c)) => c.to_string(),
                    _ => {
                        let name = r.as_ref().to_string();
                        entity(&name).map(String::from).unwrap_or_else(|| format!("&{name};"))
                    }
                };
                out.push(Ev::Text(text));
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(e) => return Err(format!("the XML cannot be read at byte {}: {e}", r.buffer_position())),
        }
        buf.clear();
    }
    Ok(out)
}

pub fn attr<'a>(attrs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == name || k.rsplit(':').next() == Some(name)).map(|(_, v)| v.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entities_and_prefixes() {
        let ev = events(b"<w:p a='1'><w:t xml:space=\"preserve\">caf&#233; &amp; &nbsp;tea&hellip;</w:t><br/></w:p>").unwrap();
        let text: String = ev.iter().filter_map(|e| if let Ev::Text(t) = e { Some(t.as_str()) } else { None }).collect();
        assert_eq!(text, "café & \u{00A0}tea\u{2026}");
        assert!(matches!(&ev[0], Ev::Start { name, attrs } if name == "p" && attr(attrs, "a") == Some("1")));
        assert!(ev.contains(&Ev::Empty { name: "br".into(), attrs: vec![] }));
    }
}
