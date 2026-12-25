//! A part of a file: Safari asks for a video piece by piece and plays none without it.

use std::ops::Range;

#[derive(Debug, PartialEq, Eq)]
pub enum Asked {
    Whole,
    Part(Range<usize>),
    /// The file has nothing there.
    Nothing,
}

/// What a `Range` header wants of a file with `length` bytes. One that is not understood,
/// or wants more parts at once, is as if there was none.
pub fn asked(header: &str, length: usize) -> Asked {
    let bytes = header
        .split_once('=')
        .filter(|(unit, _)| unit.trim().eq_ignore_ascii_case("bytes"))
        .and_then(|(_, range)| range.split_once('-'));
    let Some((first, last)) = bytes else {
        return Asked::Whole;
    };
    let part = match (number(first), number(last)) {
        (Some(first), Some(last)) if first <= last => first..last.saturating_add(1).min(length),
        (Some(first), None) if last.trim().is_empty() => first..length,
        (None, Some(count)) if first.trim().is_empty() => length.saturating_sub(count)..length,
        _ => return Asked::Whole,
    };
    if part.is_empty() {
        Asked::Nothing
    } else {
        Asked::Part(part)
    }
}

/// One too large to be counted with is past the end of any file.
fn number(text: &str) -> Option<usize> {
    let text = text.trim();
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| text.parse().unwrap_or(usize::MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_ends_where_the_file_does() {
        for (header, part) in [
            ("bytes=0-1", 0..2),
            ("bytes=0-", 0..100),
            ("bytes=40-49", 40..50),
            ("bytes=99-99", 99..100),
            ("bytes=90-1000", 90..100),
            ("bytes=5-99999999999999999999999", 5..100),
            ("bytes=-10", 90..100),
            ("bytes=-1000", 0..100),
            ("Bytes = 3-4", 3..5),
        ] {
            assert_eq!(asked(header, 100), Asked::Part(part), "{header}");
        }
    }

    #[test]
    fn there_is_nothing_past_the_end() {
        for header in [
            "bytes=100-",
            "bytes=100-200",
            "bytes=-0",
            "bytes=99999999999999999999999-",
        ] {
            assert_eq!(asked(header, 100), Asked::Nothing, "{header}");
        }
        assert_eq!(asked("bytes=0-", 0), Asked::Nothing);
    }

    #[test]
    fn what_is_not_understood_gets_the_whole_file() {
        for header in [
            "",
            "bytes",
            "bytes=",
            "bytes=-",
            "bytes=5",
            "bytes=5-4",
            "bytes=a-b",
            "bytes=+1-2",
            "bytes=1-2x",
            "bytes=0-1,5-6",
            "bytes=0-,5-6",
            "lines=1-2",
        ] {
            assert_eq!(asked(header, 100), Asked::Whole, "{header}");
        }
    }
}
