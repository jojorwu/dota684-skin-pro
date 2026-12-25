//! Минимальный разбор `.vmt` (KeyValues): имя шейдера и пары `ключ значение` верхнего уровня.
//! shortcut: шейдер "patch" (include/replace) не раскрывается — в материалах карты его нет.
use std::collections::HashMap;

pub struct Vmt {
    pub shader: String,
    pub keys: HashMap<String, String>,
}

fn tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut it = text.chars().peekable();
    while let Some(&c) = it.peek() {
        match c {
            c if c.is_whitespace() => {
                it.next();
            }
            '/' => {
                it.next();
                if it.peek() == Some(&'/') {
                    for c in it.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    out.push("/".into());
                }
            }
            '{' | '}' => {
                out.push(c.to_string());
                it.next();
            }
            '"' => {
                it.next();
                out.push(it.by_ref().take_while(|&c| c != '"').collect());
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = it.peek() {
                    if c.is_whitespace() || c == '{' || c == '}' || c == '"' {
                        break;
                    }
                    s.push(c);
                    it.next();
                }
                out.push(s);
            }
        }
    }
    out
}

pub fn parse(text: &str) -> Option<Vmt> {
    let t = tokens(text);
    let shader = t.first()?.to_ascii_lowercase();
    let mut keys = HashMap::new();
    let (mut depth, mut i) = (0, 1);
    while i < t.len() {
        match t[i].as_str() {
            "{" => depth += 1,
            "}" => depth -= 1,
            k if depth == 1 && t.get(i + 1).is_some_and(|v| v != "{" && v != "}") => {
                keys.insert(k.trim().to_ascii_lowercase(), t[i + 1].trim().to_string());
                i += 1;
            }
            _ => {} // ключ вложенного блока (`"<DX90_20b" { … }`) — пропускаем вместе с блоком по depth
        }
        i += 1;
    }
    Some(Vmt { shader, keys })
}

