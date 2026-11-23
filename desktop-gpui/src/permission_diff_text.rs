use super::{File, Row};

pub(super) fn compact((path, old, new): (&str, &str, &str), start: usize) -> Option<File> {
    let (old, new) = (old.replace("\r\n", "\n"), new.replace("\r\n", "\n"));
    let old: Vec<_> = old.lines().collect();
    let new: Vec<_> = new.lines().collect();
    let prefix = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let suffix = old[prefix..]
        .iter()
        .rev()
        .zip(new[prefix..].iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if prefix == old.len() && prefix == new.len() {
        return None;
    }
    let begin = prefix.saturating_sub(2);
    let mut rows = Vec::new();
    for i in begin..prefix {
        rows.push(Row {
            old: Some(start + i),
            new: Some(start + i),
            sign: ' ',
            text: old[i].into(),
        });
    }
    for i in prefix..old.len() - suffix {
        rows.push(Row {
            old: Some(start + i),
            new: None,
            sign: '-',
            text: old[i].into(),
        });
    }
    for i in prefix..new.len() - suffix {
        rows.push(Row {
            old: None,
            new: Some(start + i),
            sign: '+',
            text: new[i].into(),
        });
    }
    for i in 0..suffix.min(2) {
        rows.push(Row {
            old: Some(start + old.len() - suffix + i),
            new: Some(start + new.len() - suffix + i),
            sign: ' ',
            text: new[new.len() - suffix + i].into(),
        });
    }
    Some(File {
        path: super::normalize(path),
        mode: "修改",
        rows,
    })
}
