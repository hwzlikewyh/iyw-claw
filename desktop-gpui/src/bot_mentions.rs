use super::Profile;

fn delimiter(c: char) -> bool {
    !c.is_alphanumeric() && !"_/\\".contains(c)
}

fn matches(text: &str, name: &str) -> bool {
    text.strip_prefix(name).is_some_and(|tail| tail.chars().next().is_none_or(delimiter))
}

pub(super) fn recipients(text: &str, members: &[Profile]) -> Result<Vec<i32>, String> {
    let mut ids = Vec::new();
    if !text.contains('@') {
        return Ok(ids);
    }
    let plain = visible(text);
    let names: Vec<_> = members.iter().map(|b| b.name.to_lowercase()).collect();
    let mut end = 0;
    for (at, _) in plain.match_indices('@') {
        if at < end || plain[..at].chars().next_back().is_some_and(|c| !delimiter(c) || ".@#".contains(c)) {
            continue;
        }
        let rest = &plain[at + 1..];
        let named =
            names.iter().enumerate().filter(|(_, name)| matches(rest, name)).max_by_key(|(_, name)| name.len());
        let alias = ["everyone", "所有人"].into_iter().find(|name| matches(rest, name));
        if let Some(alias) = alias.filter(|a| named.is_none_or(|(_, n)| n.len() <= a.len())) {
            ids = members.iter().filter(|b| b.enabled).map(|b| b.id).collect();
            end = at + 1 + alias.len();
            continue;
        }
        let Some((index, name)) = named else { continue };
        let bot = &members[index];
        if !bot.enabled || names.iter().filter(|n| *n == name).count() > 1 {
            return Err("提及的 Bot 已停用或名称不唯一，请重新选择。".into());
        }
        end = at + 1 + name.len();
        if !ids.contains(&bot.id) {
            ids.push(bot.id);
        }
    }
    Ok(ids)
}

fn visible(text: &str) -> String {
    let mut output = String::new();
    let mut fence = None;
    let mut history = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().filter(|c| "\x60~".contains(*c));
        let count = trimmed.chars().take_while(|c| Some(*c) == marker).count();
        if let Some((previous, width)) = fence {
            if marker == previous && count >= width && trimmed[count..].trim().is_empty() {
                fence = None;
            }
        } else if count >= 3 {
            fence = Some((marker, count));
        } else if !line.starts_with("    ")
            && !line.starts_with('\t')
            && !trimmed.starts_with('>')
            && !trimmed.starts_with("&gt;")
        {
            prose(line, &mut history, &mut output);
        }
        output.push('\n');
    }
    output.to_lowercase()
}

fn prose(mut line: &str, history: &mut bool, out: &mut String) {
    const END: &str = "</quoted_room_history>";
    while !line.is_empty() {
        if *history {
            let Some((_, tail)) = line.split_once(END) else { return };
            line = tail;
            *history = false;
        } else if line.starts_with("<quoted_room_history>") {
            *history = true;
        } else if let Some(tail) = skip(line) {
            line = tail;
        } else {
            let current = line.chars().next().unwrap();
            out.push(current);
            line = &line[current.len_utf8()..];
            continue;
        }
        out.push(' ');
    }
}

fn skip(line: &str) -> Option<&str> {
    let first = line.chars().next()?;
    let tail = &line[first.len_utf8()..];
    match first {
        '[' => {
            let (_, url) = tail.split_once("](")?;
            if !url.starts_with("iyw-claw://") && !url.starts_with("file://") {
                return None;
            }
            Some(url.split_once(')')?.1)
        }
        '@' => {
            let bytes = tail.as_bytes();
            let drive = bytes.len() >= 3
                && bytes[0].is_ascii_alphabetic()
                && bytes[1] == b':'
                && matches!(bytes[2], b'/' | b'\\');
            if drive || tail.starts_with(['/', '~', '\\']) {
                Some(&tail[tail.find(char::is_whitespace).unwrap_or(tail.len())..])
            } else {
                None
            }
        }
        '\x60' => Some(
            line.trim_start_matches('\x60').split_once('\x60').map_or("", |(_, s)| s.trim_start_matches('\x60')),
        ),
        _ => {
            let close = match first {
                '"' | '\'' => first,
                '“' => '”',
                '「' => '」',
                '『' => '』',
                '‘' => '’',
                _ => return None,
            };
            Some(tail.split_once(close)?.1)
        }
    }
}
