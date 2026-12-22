const SENSITIVE_KEYS: &[&str] = &[
    "password",
    "passwd",
    "pwd",
    "secret",
    "api_key",
    "apikey",
    "api-key",
    "access_token",
    "refresh_token",
    "auth_token",
    "client_secret",
    "private_key",
    "authorization",
    "token",
    "cookie",
    "set-cookie",
    "x-api-key",
    "session_id",
];

pub fn redact(input: &str) -> String {
    let mut output = redact_url_credentials(input);
    output = redact_bearer_tokens(&output);
    output = redact_prefixed_tokens(&output);
    output = redact_kv_secrets(&output);
    output
}

fn redact_url_credentials(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(rel_scheme) = input[cursor..].find("://") {
        let scheme_end = cursor + rel_scheme + 3;
        result.push_str(&input[cursor..scheme_end]);

        let rest = &input[scheme_end..];
        let boundary = rest
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | ')'))
            .unwrap_or(rest.len());
        let authority_and_path = &rest[..boundary];
        let authority_end = authority_and_path
            .find('/')
            .unwrap_or(authority_and_path.len());
        let authority = &authority_and_path[..authority_end];

        if let Some(at_pos) = authority.rfind('@') {
            if authority[..at_pos].contains(':') {
                result.push_str("[REDACTED]@");
                result.push_str(&authority[at_pos + 1..]);
                result.push_str(&authority_and_path[authority_end..]);
            } else {
                result.push_str(authority_and_path);
            }
        } else {
            result.push_str(authority_and_path);
        }

        cursor = scheme_end + boundary;
    }

    result.push_str(&input[cursor..]);
    result
}

fn redact_bearer_tokens(input: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0;

    while let Some(rel) = lower[cursor..].find("bearer ") {
        let start = cursor + rel;
        let token_start = start + 7;
        result.push_str(&input[cursor..token_start]);

        let rest = &input[token_start..];
        let token_end = rest
            .find(|ch: char| ch.is_whitespace() || matches!(ch, '"' | '\'' | ',' | ';' | '}'))
            .unwrap_or(rest.len());

        if token_end > 0 {
            result.push_str("[REDACTED]");
            cursor = token_start + token_end;
        } else {
            cursor = token_start;
        }
    }

    result.push_str(&input[cursor..]);
    result
}

fn redact_prefixed_tokens(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0;
    let bytes = input.as_bytes();

    while cursor < bytes.len() {
        let slice = &input[cursor..];
        let matched_prefix = if slice.starts_with("AKIA") && is_token_len(slice, 20, 20) {
            Some("AKIA")
        } else if slice.starts_with("sk-") && is_token_len(slice, 20, 200) {
            Some("sk-")
        } else if slice.starts_with("ghp_") && is_token_len(slice, 24, 200) {
            Some("ghp_")
        } else if slice.starts_with("eyJ") && is_jwt_like(slice) {
            Some("eyJ")
        } else {
            None
        };

        if let Some(_prefix) = matched_prefix
            && is_word_boundary_before(input, cursor)
        {
            let token_len = slice
                .find(|ch: char| !is_token_char(ch))
                .unwrap_or(slice.len());
            result.push_str("[REDACTED]");
            cursor += token_len;
            continue;
        }

        let ch = slice.chars().next().unwrap();
        result.push(ch);
        cursor += ch.len_utf8();
    }

    result
}

fn redact_kv_secrets(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let lower = input.to_ascii_lowercase();
    let mut cursor = 0;

    while cursor < input.len() {
        let slice = &input[cursor..];
        let lower_slice = &lower[cursor..];

        let mut matched: Option<usize> = None;
        for &key in SENSITIVE_KEYS {
            if lower_slice.starts_with(key) && is_key_boundary_before(input, cursor) {
                matched = Some(key.len());
                break;
            }
        }

        if let Some(key_len) = matched {
            let after_key = cursor + key_len;
            let rest = &input[after_key..];
            let sep_opt = consume_kv_separator(rest);

            if let Some((prefix_len, quote)) = sep_opt {
                let value_start = after_key + prefix_len;
                let value_rest = &input[value_start..];
                let value_end = match quote {
                    Some(q) => find_closing_quote(value_rest, q),
                    None => value_rest
                        .find(|ch: char| {
                            ch.is_whitespace() || matches!(ch, ',' | ';' | '}' | ']' | '&' | ')')
                        })
                        .unwrap_or(value_rest.len()),
                };

                result.push_str(&input[cursor..value_start]);
                if value_end > 0 {
                    result.push_str("[REDACTED]");
                }
                cursor = value_start + value_end;
                continue;
            }
        }

        let ch = slice.chars().next().unwrap();
        result.push(ch);
        cursor += ch.len_utf8();
    }

    result
}

fn consume_kv_separator(rest: &str) -> Option<(usize, Option<char>)> {
    let mut chars = rest.char_indices().peekable();

    // Optional closing quote of a JSON key before `:` (e.g. `"password": "..."`).
    if let Some(&(_, ch)) = chars.peek()
        && matches!(ch, '"' | '\'')
    {
        chars.next();
    }

    while let Some(&(_, ch)) = chars.peek() {
        if ch == ' ' || ch == '\t' {
            chars.next();
        } else {
            break;
        }
    }

    let &(sep_idx, sep) = chars.peek()?;
    if sep != '=' && sep != ':' {
        return None;
    }
    chars.next();
    let mut offset = sep_idx + sep.len_utf8();

    while let Some(&(idx, ch)) = chars.peek() {
        if ch == ' ' || ch == '\t' {
            chars.next();
            offset = idx + ch.len_utf8();
        } else {
            break;
        }
    }

    if let Some(&(q_idx, q)) = chars.peek()
        && matches!(q, '"' | '\'')
    {
        return Some((q_idx + q.len_utf8(), Some(q)));
    }

    Some((offset, None))
}

fn find_closing_quote(input: &str, quote: char) -> usize {
    let mut escaped = false;

    for (idx, ch) in input.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
            continue;
        }
        if ch == quote {
            return idx;
        }
    }

    input.len()
}

fn is_token_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.')
}

fn is_token_len(slice: &str, min_len: usize, max_len: usize) -> bool {
    let len = slice
        .find(|ch: char| !is_token_char(ch))
        .unwrap_or(slice.len());
    (min_len..=max_len).contains(&len)
}

fn is_jwt_like(slice: &str) -> bool {
    let len = slice
        .find(|ch: char| !is_token_char(ch))
        .unwrap_or(slice.len());
    len >= 30 && slice[..len].matches('.').count() == 2
}

fn is_word_boundary_before(input: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    input[..pos]
        .chars()
        .next_back()
        .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_')
}

fn is_key_boundary_before(input: &str, pos: usize) -> bool {
    if pos == 0 {
        return true;
    }
    input[..pos]
        .chars()
        .next_back()
        .is_none_or(|ch| !ch.is_ascii_alphanumeric() && ch != '_' && ch != '-')
}
