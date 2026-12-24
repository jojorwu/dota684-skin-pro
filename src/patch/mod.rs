pub mod items_game;
pub mod pcf;
pub mod soundscript;

/// Разница скобок {} в строке, игнорируя скобки внутри строковых литералов KeyValues.
pub(crate) fn brace_delta(line: &str) -> i32 {
    let mut delta = 0i32;
    let mut in_str = false;
    let mut esc = false;
    for c in line.chars() {
        if in_str {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == '"' {
                in_str = false;
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

#[cfg(test)]
mod tests {
    use super::brace_delta;

    #[test]
    fn braces_inside_strings_ignored() {
        assert_eq!(brace_delta("\"desc\" \"has {} braces\""), 0);
        assert_eq!(brace_delta("{"), 1);
        assert_eq!(brace_delta("}\"x{\""), -1);
    }
}
