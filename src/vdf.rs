//! Минималистичный парсер KeyValues/VDF (Dota-стиль): вложенные объекты, массивы, строки.

#[derive(Debug, Clone)]
pub enum Vdf {
    Str(String),
    Obj(Vec<(String, Vdf)>),
    /// Массивы парсятся, но потребителем пока не читаются.
    #[allow(dead_code)]
    Arr(Vec<Vdf>),
}

impl Vdf {
    pub fn get(&self, key: &str) -> Option<&Vdf> {
        match self {
            Vdf::Obj(pairs) => pairs.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Vdf::Str(s) => Some(s),
            _ => None,
        }
    }

    /// Итерирует по парам объекта (пусто, если не объект).
    pub fn obj_pairs(&self) -> Vec<(&str, &Vdf)> {
        match self {
            Vdf::Obj(pairs) => pairs.iter().map(|(k, v)| (k.as_str(), v)).collect(),
            _ => Vec::new(),
        }
    }

    pub fn is_obj(&self) -> bool {
        matches!(self, Vdf::Obj(_))
    }
}

struct Parser<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Parser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' {
                self.pos += 1;
            } else if c == b'/' && self.pos + 1 < self.b.len() && self.b[self.pos + 1] == b'/' {
                while self.pos < self.b.len() && self.b[self.pos] != b'\n' {
                    self.pos += 1;
                }
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.pos).copied()
    }

    fn read_quoted(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = Vec::new();
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c == b'"' {
                self.pos += 1;
                return Some(String::from_utf8_lossy(&out).into_owned());
            }
            if c == b'\\' && self.pos + 1 < self.b.len() {
                // Экранированный символ: берём его как есть (\" \n \\ ...).
                out.push(self.b[self.pos + 1]);
                self.pos += 2;
                continue;
            }
            out.push(c);
            self.pos += 1;
        }
        // Незакрытая кавычка: возвращаем накопленное.
        Some(String::from_utf8_lossy(&out).into_owned())
    }

    fn read_bare(&mut self) -> Option<String> {
        let start = self.pos;
        while self.pos < self.b.len() {
            let c = self.b[self.pos];
            if c == b' ' || c == b'\t' || c == b'\r' || c == b'\n' || c == b'{' || c == b'}' || c == b'[' || c == b']' || c == b',' {
                break;
            }
            self.pos += 1;
        }
        if self.pos == start {
            return None;
        }
        Some(String::from_utf8_lossy(&self.b[start..self.pos]).into_owned())
    }

    /// Парсит объект до соответствующей '}' (или EOF).
    fn parse_obj(&mut self) -> Vdf {
        let mut pairs: Vec<(String, Vdf)> = Vec::new();
        loop {
            self.skip_ws();
            match self.peek() {
                None => break,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => {}
            }
            let key = match self.read_quoted().or_else(|| self.read_bare()) {
                Some(k) => k,
                None => break,
            };
            self.skip_ws();
            if self.peek() == Some(b'{') {
                self.pos += 1;
                let val = self.parse_obj();
                pairs.push((key, val));
            } else {
                let val = self.parse_value();
                pairs.push((key, val));
            }
        }
        Vdf::Obj(pairs)
    }

    /// Значение: строка, массив или скаляр.
    fn parse_value(&mut self) -> Vdf {
        self.skip_ws();
        if self.peek() == Some(b'[') {
            self.pos += 1;
            let mut items = Vec::new();
            loop {
                self.skip_ws();
                match self.peek() {
                    None => break,
                    Some(b']') => {
                        self.pos += 1;
                        break;
                    }
                    _ => {}
                }
                if let Some(s) = self.read_quoted() {
                    items.push(Vdf::Str(s));
                } else if let Some(s) = self.read_bare() {
                    items.push(Vdf::Str(s));
                } else {
                    self.pos += 1;
                }
            }
            Vdf::Arr(items)
        } else if let Some(s) = self.read_quoted() {
            Vdf::Str(s)
        } else if let Some(s) = self.read_bare() {
            Vdf::Str(s)
        } else {
            Vdf::Str(String::new())
        }
    }
}

/// Парсит весь текст как один корневой объект (съедает внешнюю обёртку `{...}`).
pub fn parse(text: &str) -> Vdf {
    let mut p = Parser { b: text.as_bytes(), pos: 0 };
    p.skip_ws();
    if p.peek() == Some(b'{') {
        p.pos += 1;
    }
    p.parse_obj()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_nested() {
        let v = parse(r#"
            "ROOT" {
                "a" "1"
                "b" { "c" "x" "d" "y" }
                "arr" [ "1" "2" ]
            }
        "#);
        assert_eq!(v.get("ROOT").unwrap().get("a").unwrap().as_str(), Some("1"));
        assert_eq!(v.get("ROOT").unwrap().get("b").unwrap().get("c").unwrap().as_str(), Some("x"));
        assert!(v.get("ROOT").unwrap().get("arr").unwrap().is_obj() == false);
    }

    #[test]
    fn escaped_quotes_in_strings() {
        let v = parse(r#"{"a" "he said \"hi\""}"#);
        assert_eq!(v.get("a").unwrap().as_str(), Some("he said \"hi\""));
    }
}
